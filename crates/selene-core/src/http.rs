use std::future::Future;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use futures_util::stream::FuturesUnordered;
use futures_util::{FutureExt, StreamExt, TryFutureExt};
use reqwest::redirect::Policy;
use reqwest::{Client, Request, RequestBuilder, Response, StatusCode, Url};
use serde::de::DeserializeOwned;

use crate::{Error, Result};

mod body;
mod catalog;
mod mirrors;

pub(crate) use body::{Body, read_body, read_metadata};
pub(crate) use catalog::{CatalogMemo, catalog_json};
pub(crate) use mirrors::{cacheable_library, file_sources, quilt_library, with_copies};

/// Modrinth asks API clients to identify themselves with a contactable user agent.
pub const USER_AGENT: &str = concat!(
    "SeleneLauncher/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/LunixSudo/selene-launcher)"
);

/// Hosts that serve the same files, first the main one. Only mirrors the projects run or list
/// themselves: Mojang's older domains, Fabric's fallbacks from its installer and the mirrors
/// in Forge's `mirrors-2.0.json`.
const MIRRORS: &[&[&str]] = &[
    &[
        "https://piston-meta.mojang.com/",
        "https://launchermeta.mojang.com/",
    ],
    &[
        "https://piston-data.mojang.com/",
        "https://launcher.mojang.com/",
    ],
    &[
        "https://meta.fabricmc.net/",
        "https://meta2.fabricmc.net/",
        "https://meta3.fabricmc.net/",
    ],
    &[
        "https://maven.fabricmc.net/",
        "https://maven2.fabricmc.net/",
        "https://maven3.fabricmc.net/",
    ],
    &[
        "https://maven.minecraftforge.net/",
        "https://maven.creeperhost.net/",
    ],
    &[
        "https://repo.maven.apache.org/maven2/",
        "https://repo1.maven.org/maven2/",
    ],
];

/// BMCLAPI, a public copy of the official hosts. It is often reachable where
/// they are not, so it is asked once every official host has failed. Files are checked against
/// the checksums of the index they are listed in, which comes from the copy as well when the
/// official one cannot be had.
const BMCLAPI: &str = "https://bmclapi2.bangbang93.com/";
/// MCIM, a public copy of the Modrinth and CurseForge APIs and files. Like
/// BMCLAPI it is only asked when the official site fails. Mod files are checked against the
/// catalog's checksums, which come from the copy too when the catalog itself is down.
const MCIM: &str = "https://mod.mcimirror.top/";
const FALLBACKS: &[(&str, &str)] = &[
    ("https://piston-meta.mojang.com/", BMCLAPI),
    ("https://launchermeta.mojang.com/", BMCLAPI),
    ("https://piston-data.mojang.com/", BMCLAPI),
    ("https://launcher.mojang.com/", BMCLAPI),
    (
        "https://resources.download.minecraft.net/",
        "https://bmclapi2.bangbang93.com/assets/",
    ),
    (
        "https://libraries.minecraft.net/",
        "https://bmclapi2.bangbang93.com/maven/",
    ),
    (
        "https://meta.fabricmc.net/",
        "https://bmclapi2.bangbang93.com/fabric-meta/",
    ),
    (
        "https://maven.fabricmc.net/",
        "https://bmclapi2.bangbang93.com/maven/",
    ),
    (
        "https://maven.minecraftforge.net/",
        "https://bmclapi2.bangbang93.com/maven/",
    ),
    (
        "https://files.minecraftforge.net/maven/",
        "https://bmclapi2.bangbang93.com/maven/",
    ),
    (
        "https://files.minecraftforge.net/",
        "https://bmclapi2.bangbang93.com/maven/",
    ),
    (
        "https://maven.neoforged.net/releases/",
        "https://bmclapi2.bangbang93.com/maven/",
    ),
    (
        "https://api.modrinth.com/v2/",
        "https://mod.mcimirror.top/modrinth/v2/",
    ),
    ("https://cdn.modrinth.com/", MCIM),
    (
        "https://api.curseforge.com/v1/",
        "https://mod.mcimirror.top/curseforge/v1/",
    ),
    ("https://edge.forgecdn.net/", MCIM),
    ("https://mediafilez.forgecdn.net/", MCIM),
];

/// A host that failed is skipped for a while, so a blocked one does not cost a timeout for
/// every file of a download.
const HOST_RETRY_AFTER: Duration = Duration::from_mins(5);
static DOWN_HOSTS: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

/// Limits the requests made inside a scope to one kind of source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Only {
    Official,
    Fallbacks,
}

tokio::task_local! {
    static ONLY: Only;
}

/// Limits the transfer to the publisher and its official mirrors.
pub async fn official_only<F: Future>(future: F) -> F::Output {
    ONLY.scope(Only::Official, future).await
}

/// Uses only the copies where alternatives are available.
pub async fn fallbacks_only<F: Future>(future: F) -> F::Output {
    ONLY.scope(Only::Fallbacks, future).await
}

fn only() -> Option<Only> {
    ONLY.try_with(|only| *only).ok()
}

pub fn client() -> Result<Client> {
    Ok(client_builder().build()?)
}

pub(crate) fn fresh_client() -> Result<Client> {
    Ok(client_builder().http1_only().build()?)
}

// An existing connection or a compressed response may be broken. Ask for
// the original bytes on a fresh connection, keeping normal TLS and redirects.
fn retry_builder() -> reqwest::ClientBuilder {
    use reqwest::header::{ACCEPT_ENCODING, HeaderMap, HeaderValue};
    let mut defaults = HeaderMap::new();
    defaults.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    client_builder().http1_only().default_headers(defaults)
}

pub(crate) fn retry_client() -> Result<Client> {
    Ok(retry_builder().build()?)
}

pub(crate) fn recovery_client() -> Result<Client> {
    Ok(retry_builder()
        .redirect(Policy::none())
        .pool_max_idle_per_host(0)
        .build()?)
}

fn client_builder() -> reqwest::ClientBuilder {
    Client::builder()
        .user_agent(USER_AGENT)
        .redirect(Policy::custom(|attempt| {
            if attempt
                .previous()
                .last()
                .is_some_and(|url| url.scheme() == "https")
                && attempt.url().scheme() != "https"
            {
                return attempt.error("refused insecure redirect");
            }
            if let Some(from) = attempt.previous().last()
                && crosses_api_origin(from, attempt.url())
            {
                return attempt.error("refused cross-origin CurseForge API redirect");
            }
            Policy::default().redirect(attempt)
        }))
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
}

// A custom x-api-key header must stay on the API even if it returns a redirect.
fn crosses_api_origin(from: &Url, to: &Url) -> bool {
    from.host_str() == Some("api.curseforge.com") && from.origin() != to.origin()
}

/// The same file as `url` on each official mirror of its host.
pub fn mirrors_of(url: &str) -> Vec<String> {
    let Some((hosts, path)) = MIRRORS.iter().find_map(|hosts| {
        hosts
            .iter()
            .find_map(|host| url.strip_prefix(host))
            .map(|path| (hosts, path))
    }) else {
        return Vec::new();
    };
    hosts
        .iter()
        .filter(|host| !url.starts_with(**host))
        .map(|host| format!("{host}{path}"))
        .collect()
}

/// The same file as `url` on BMCLAPI or MCIM, for hosts they copy.
pub fn fallback_of(url: &str) -> Option<String> {
    let mirrors = mirrors_of(url);
    std::iter::once(url)
        .chain(mirrors.iter().map(String::as_str))
        .find_map(|url| {
            FALLBACKS.iter().find_map(|(official, copy)| {
                url.strip_prefix(official)
                    .map(|rest| format!("{copy}{rest}"))
            })
        })
}

/// `path` on BMCLAPI, for its own APIs that have no official counterpart to map from.
pub fn bmclapi(path: &str) -> Option<String> {
    (only() != Some(Only::Official)).then(|| format!("{BMCLAPI}{path}"))
}

fn is_catalog(url: &str) -> bool {
    url.starts_with("https://api.curseforge.com/v1/")
        || url.starts_with("https://api.modrinth.com/v2/")
}

fn is_fallback(url: &str) -> bool {
    url.starts_with(BMCLAPI) || url.starts_with(MCIM) || url.starts_with(mirrors::MODRINTH)
}

pub(crate) fn can_race_file(url: &str) -> bool {
    !url.starts_with(MCIM) && !is_down(url)
}

pub(crate) const MAX_RETRY_WAIT: Duration = Duration::from_secs(8);

pub(crate) fn retry_delay(error: &Error) -> Option<Duration> {
    match error {
        Error::RetryAfter(delay) if *delay <= MAX_RETRY_WAIT => Some(*delay),
        Error::SourceStalled
        | Error::DownloadInterrupted {
            exhausted: false, ..
        } => Some(Duration::from_millis(400)),
        Error::Http(err)
            if err.is_timeout()
                || err.is_connect()
                || err.is_request()
                || err.is_body()
                || err.is_decode()
                || err.status().is_some_and(
                    |status| matches!(status.as_u16(), 408 | 500 | 502..=504 | 520..=524),
                ) =>
        {
            Some(Duration::from_millis(400))
        }
        _ => None,
    }
}

pub(crate) fn retry_after(response: &Response) -> Option<Duration> {
    use jiff::fmt::rfc2822::DateTimeParser;
    use reqwest::header::{DATE, RETRY_AFTER};
    let headers = response.headers();
    let value = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(Duration::from_secs(seconds));
    }
    let parser = DateTimeParser::new();
    let retry = parser.parse_timestamp(value).ok()?;
    let now = headers
        .get(DATE)
        .and_then(|date| parser.parse_timestamp(date.as_bytes()).ok())
        .unwrap_or_else(jiff::Timestamp::now);
    Some(Duration::try_from(retry - now).unwrap_or_default())
}

pub(crate) fn requested_wait(response: &Response) -> Option<Duration> {
    let status = response.status();
    if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
        retry_after(response)
    } else {
        None
    }
}

pub(crate) fn sources_for(url: &str) -> Vec<String> {
    if url.contains(['?', '#', '\\']) {
        return vec![url.to_owned()];
    }
    let mut sources = vec![url.to_owned()];
    sources.extend(mirrors_of(url));
    match (only(), fallback_of(url)) {
        (Some(Only::Official), _) => {}
        (Some(Only::Fallbacks), Some(copy)) => sources = vec![copy],
        (_, copy) => sources.extend(copy),
    }
    sources
}

pub async fn get(client: &Client, url: &str) -> Result<Response> {
    checked_get(client, sources_for(url), None, |response| {
        std::future::ready(Ok(response))
    })
    .await
}

pub(crate) fn with_idle_timeout<T>(
    timeout: Option<Duration>,
    action: impl Future<Output = Result<T>>,
) -> impl Future<Output = Result<T>> {
    let Some(limit) = timeout else {
        return action.left_future();
    };
    tokio::time::timeout(limit, action)
        .map(|result| result.unwrap_or(Err(Error::SourceStalled)))
        .right_future()
}

/// Validate small responses before choosing a winner. Even after HTTP 200 a
/// source can stall or send a truncated document instead of the requested data.
pub(crate) async fn checked_get<T, F: Future<Output = Result<T>>>(
    client: &Client,
    mut sources: Vec<String>,
    timeout: Option<Duration>,
    check: impl Fn(Response) -> F,
) -> Result<T> {
    sources.sort_by_key(|source| is_down(source));
    let sources = sources
        .into_iter()
        .map(|source| (source.clone(), source))
        .collect();
    let request = |url| {
        let request = client.get(url);
        let request = match timeout {
            Some(limit) => request.timeout(limit),
            None => request,
        };
        request.send().map_err(Error::from)
    };
    race_with(sources, request, check).await
}

pub(crate) async fn metadata<T>(
    client: &Client,
    url: &str,
    validate: impl Fn(Vec<u8>) -> Result<T>,
) -> Result<T> {
    fetch_metadata(client, sources_for(url), None, validate).await
}

/// Loader profiles and version indexes are small. A stalled connection
/// should not hold up the whole installation for the usual file timeout.
pub(crate) async fn metadata_from<T>(
    client: &Client,
    sources: Vec<String>,
    validate: impl Fn(Vec<u8>) -> Result<T>,
) -> Result<T> {
    fetch_metadata(client, sources, Some(Duration::from_secs(4)), validate).await
}

async fn fetch_metadata<T>(
    client: &Client,
    sources: Vec<String>,
    timeout: Option<Duration>,
    validate: impl Fn(Vec<u8>) -> Result<T>,
) -> Result<T> {
    checked_get_with_retry(client, sources, timeout, |response| async {
        validate(read_metadata(client, response).await?)
    })
    .await
}

/// Public GETs validate the body before considering an attempt successful.
/// Keep the same response limits and validation for the uncompressed retry.
pub(crate) async fn checked_get_with_retry<T, F: Future<Output = Result<T>>>(
    client: &Client,
    sources: Vec<String>,
    timeout: Option<Duration>,
    check: impl Fn(Response) -> F,
) -> Result<T> {
    let retry = sources.first().cloned();
    let result = checked_get(client, sources, timeout, &check).await;
    if let Err(error) = &result
        && let Some(delay) = retry_delay(error)
        && let Some(source) = retry
    {
        // Two profile URLs may have shared a stalled HTTP/2 connection.
        // Retry the primary on its own connection without compression.
        tokio::time::sleep(delay).await;
        let fresh = retry_client()?;
        let response = fresh.get(source);
        let response = match timeout {
            Some(_) => response.timeout(Duration::from_secs(10)),
            None => response,
        }
        .send()
        .await?;
        if let Some(wait) = requested_wait(&response) {
            return Err(Error::RetryAfter(wait));
        }
        return check(response).await;
    }
    result
}

/// Sends an API request, and the same request to the API's copy when the API cannot be
/// reached. The copy never gets the CurseForge key or any other credential.
pub async fn send(client: &Client, request: RequestBuilder) -> Result<Response> {
    send_request(client, request.build()?).await
}

async fn send_request(client: &Client, request: Request) -> Result<Response> {
    race(api_requests(request), |request| {
        client.execute(request).map_err(Error::from)
    })
    .await
}

fn api_requests(request: Request) -> Vec<(String, Request)> {
    let source = |request: Request| (request.url().to_string(), request);
    let copy = if only() == Some(Only::Official) {
        None
    } else {
        copy_of(&request)
    };
    let Some(copy) = copy else {
        return vec![source(request)];
    };
    if only() == Some(Only::Fallbacks) {
        return vec![source(copy)];
    }
    let mut requests = [request, copy];
    // Hosts that failed lately go last, still there in case the others fail too.
    requests.sort_by_key(|request| is_down(request.url().as_str()));

    requests.into_iter().map(source).collect()
}

fn catalog_lookup(url: &Url) -> bool {
    if !is_catalog(url.as_str()) {
        return false;
    }
    let path = url.path();
    let allowed: &[&str] = match url.host_str() {
        Some("api.modrinth.com")
            if matches!(path, "/v2/search" | "/v2/tag/category" | "/v2/projects")
                || path.starts_with("/v2/project/")
                || path.starts_with("/v2/version/") =>
        {
            &[
                "query",
                "facets",
                "index",
                "offset",
                "limit",
                "game_versions",
                "loaders",
                "ids",
            ]
        }
        Some("api.curseforge.com") if path == "/v1/categories" || path.starts_with("/v1/mods/") => {
            &[
                "gameId",
                "classId",
                "gameVersion",
                "searchFilter",
                "sortField",
                "sortOrder",
                "index",
                "pageSize",
                "modLoaderType",
                "categoryIds",
            ]
        }
        _ => return false,
    };
    url.query_pairs()
        .all(|(name, _)| allowed.contains(&name.as_ref()))
}

/// The same request to the API's copy, without the credentials meant for the API itself.
fn copy_of(request: &Request) -> Option<Request> {
    let original = request.url();
    let public = match *request.method() {
        reqwest::Method::GET => request.body().is_none() && catalog_lookup(original),
        reqwest::Method::POST => matches!(
            original.as_str(),
            "https://api.modrinth.com/v2/version_files"
                | "https://api.modrinth.com/v2/version_files/update"
                | "https://api.curseforge.com/v1/mods"
                | "https://api.curseforge.com/v1/mods/files"
                | "https://api.curseforge.com/v1/fingerprints/432"
        ),
        _ => false,
    };
    if !public
        || !original.username().is_empty()
        || original.password().is_some()
        || original.fragment().is_some()
    {
        return None;
    }
    let url = Url::parse(&fallback_of(original.as_str())?).ok()?;
    let mut copy = request.try_clone()?;
    *copy.url_mut() = url;
    let headers = copy.headers_mut();
    headers.clear();
    for name in [reqwest::header::ACCEPT, reqwest::header::CONTENT_TYPE] {
        if let Some(value) = request.headers().get(&name) {
            headers.insert(name, value.clone());
        }
    }
    Some(copy)
}

/// How long a source may keep us waiting for an answer before the next one is asked too.
/// Blocked hosts in some countries hang instead of refusing, and waiting out each of them in
/// turn is what made lists load forever.
pub(crate) const HEDGE_AFTER: Duration = Duration::from_millis(1500);

/// Sends to the sources in order, asking the next one as well whenever the ones asked so far
/// stay silent for [`HEDGE_AFTER`] or fail. A source that failed lately is only asked once
/// the others have failed, not just for being slow. The first good answer wins and the
/// requests still out are dropped. If all fail, preserve any requested backoff.
async fn race<T, F, Fut>(sources: Vec<(String, T)>, send: F) -> Result<Response>
where
    F: Fn(T) -> Fut,
    Fut: Future<Output = Result<Response>>,
{
    race_with(sources, send, |response| std::future::ready(Ok(response))).await
}

enum Attempt<T> {
    Accepted(T),
    Declined(Response),
}

async fn race_with<S, T, F, RequestFuture, Check, CheckFuture>(
    sources: Vec<(String, S)>,
    send: F,
    check: Check,
) -> Result<T>
where
    F: Fn(S) -> RequestFuture,
    RequestFuture: Future<Output = Result<Response>>,
    Check: Fn(Response) -> CheckFuture,
    CheckFuture: Future<Output = Result<T>>,
{
    let ask = |(url, item): (String, S)| {
        let request = send(item);
        let check = &check;
        async move {
            let result = match request.await {
                Ok(response)
                    if host_failed(response.status())
                        || (is_fallback(&url) && response.status() == StatusCode::NOT_FOUND) =>
                {
                    Ok(Attempt::Declined(response))
                }
                Ok(response) => check(response).await.map(Attempt::Accepted),
                Err(err) => Err(err),
            };
            (url, result)
        }
    };
    let mut waiting = std::collections::VecDeque::from(sources);
    let mut asked = FuturesUnordered::new();
    let mut last = None;
    let mut wait = None;
    loop {
        if asked.is_empty() {
            match waiting.pop_front() {
                Some(source) => asked.push(ask(source)),
                None => break,
            }
        }
        tokio::select! {
            Some((url, result)) = asked.next() => {
                match result {
                    Ok(Attempt::Accepted(value)) => return Ok(value),
                    Ok(Attempt::Declined(response)) => {
                        if host_failed(response.status()) {
                            log::warn!("{} answered {}", host_of(&url), response.status());
                            if let Some(delay) = requested_wait(&response) {
                                wait = wait.max(Some(delay));
                                waiting.retain(|(source, _)| host_of(source) != host_of(&url));
                            }
                            mark_down(&url);
                        }
                        if last.is_none() || response.status() != StatusCode::NOT_FOUND {
                            last = Some(Ok(response));
                        }
                    }
                    Err(error) => {
                        if is_catalog(&url) && matches!(&error, Error::Http(err) if err.status().is_some_and(|s| s.is_client_error())) {
                            return Err(error);
                        }
                        if matches!(error, Error::SourceStalled) {
                            mark_down(&url);
                        }
                        if let Error::Http(err) = &error && err.status().is_none() {
                            log::warn!("{} did not answer: {}", host_of(&url), failure(err));
                            mark_down(&url);
                        }
                        if let Error::RetryAfter(delay) = &error {
                            wait = wait.max(Some(*delay));
                            waiting.retain(|(source, _)| host_of(source) != host_of(&url));
                        }
                        last = Some(Err(error));
                    }
                }
            }
            () = tokio::time::sleep(HEDGE_AFTER), if waiting.front().is_some_and(|(url, _)| !is_down(url)) => {
                if let Some(source) = waiting.pop_front() {
                    asked.push(ask(source));
                }
            }
        }
    }
    if let Some(wait) = wait {
        return Err(Error::RetryAfter(wait));
    }
    check(last.ok_or(Error::NoDownloadSources)??).await
}

/// What went wrong, down to the cause the system gave, such as a refused certificate.
fn failure(err: &reqwest::Error) -> String {
    let kind = if err.is_timeout() {
        "timed out"
    } else if err.is_connect() {
        "could not connect"
    } else {
        "the request failed"
    };
    let mut cause = std::error::Error::source(err);
    while let Some(deeper) = cause.and_then(std::error::Error::source) {
        cause = Some(deeper);
    }
    match cause {
        Some(cause) => format!("{kind} ({cause})"),
        None => kind.to_owned(),
    }
}

fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host)
}

/// Whether the host of `url` failed in the last few minutes.
pub fn is_down(url: &str) -> bool {
    let host = host_of(url);
    let mut down = DOWN_HOSTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    down.retain(|(_, since)| since.elapsed() < HOST_RETRY_AFTER);
    down.iter().any(|(down, _)| down == host)
}

/// Has the host of `url` skipped for a few minutes, as after a failed request.
pub fn mark_down(url: &str) {
    let host = host_of(url).to_owned();
    let mut down = DOWN_HOSTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    down.retain(|(down, _)| *down != host);
    down.push((host, Instant::now()));
}

/// A public metadata endpoint can fail while a different representation is
/// available. Do not retry denied credentials, rate limits or invalid checksums.
pub(crate) fn can_try_alternate_metadata(error: &Error) -> bool {
    match error {
        Error::Http(err) => err.status().is_none_or(|status| {
            status.is_server_error()
                || matches!(
                    status,
                    StatusCode::FORBIDDEN | StatusCode::NOT_FOUND | StatusCode::REQUEST_TIMEOUT
                )
        }),
        Error::Json(_) | Error::NotTheFile { .. } | Error::SourceStalled => true,
        _ => false,
    }
}

pub(crate) async fn index_json<T: DeserializeOwned>(client: &Client, url: &str) -> Result<T> {
    metadata_from(client, sources_for(url), |bytes| {
        Ok(serde_json::from_slice(&bytes)?)
    })
    .await
}

pub async fn get_json<T: DeserializeOwned>(client: &Client, url: &str) -> Result<T> {
    metadata(client, url, |bytes| Ok(serde_json::from_slice(&bytes)?)).await
}

fn host_failed(status: StatusCode) -> bool {
    status.is_server_error()
        || matches!(
            status,
            StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_curseforge_api_is_restricted_to_same_origin_redirects() {
        let api = Url::parse("https://api.curseforge.com/v1/mods").unwrap();
        let changed = |url| crosses_api_origin(&api, &Url::parse(url).unwrap());
        assert!(changed("https://example.com/mods"));
        assert!(changed("http://api.curseforge.com/mods"));
        assert!(changed("https://api.curseforge.com:8443/mods"));
        assert!(!changed("https://api.curseforge.com/v1/files"));
        assert!(!crosses_api_origin(
            &Url::parse("https://example.com/").unwrap(),
            &api
        ));
    }

    #[test]
    fn finds_official_mirrors() {
        assert_eq!(
            mirrors_of("https://maven.fabricmc.net/net/fabricmc/a.jar"),
            [
                "https://maven2.fabricmc.net/net/fabricmc/a.jar",
                "https://maven3.fabricmc.net/net/fabricmc/a.jar",
            ]
        );
        assert_eq!(
            mirrors_of("https://launcher.mojang.com/v1/objects/x/client.jar"),
            ["https://piston-data.mojang.com/v1/objects/x/client.jar"]
        );
        assert_eq!(
            mirrors_of("https://cdn.modrinth.com/a.jar"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn api_copies_get_no_credentials() {
        let client = Client::new();
        let request = client
            .get("https://api.curseforge.com/v1/mods/search")
            .header("x-api-key", "secret")
            .header("cookie", "session=private")
            .header("x-private", "hidden")
            .bearer_auth("token")
            .header("accept", "application/json")
            .build()
            .unwrap();

        let copy = copy_of(&request).unwrap();

        assert_eq!(
            copy.url().as_str(),
            "https://mod.mcimirror.top/curseforge/v1/mods/search"
        );
        assert!(copy.headers().get("x-api-key").is_none());
        assert!(copy.headers().get("authorization").is_none());
        assert_eq!(copy.headers().len(), 1);
        assert_eq!(copy.headers()["accept"], "application/json");
    }

    #[test]
    fn only_public_catalog_queries_can_be_repeated() {
        let client = client().unwrap();
        for url in [
            "https://api.modrinth.com/v2/project/foo?access_token=secret",
            "https://api.modrinth.com/v2/user/me",
            "https://api.curseforge.com/v1/mods/search?private=personal",
            "https://api.curseforge.com/v1/mods/search?%61pi_key=secret",
            "https://api.curseforge.com/v1/mods?%61pi_key=secret",
            "https://cdn.modrinth.com/data/foo.jar?key=secret",
            "https://edge.forgecdn.net/files/file.jar?sig=private",
        ] {
            let request = client.get(url).build().unwrap();
            assert!(copy_of(&request).is_none());
        }
        let files = "https://api.modrinth.com/v2/version_files";
        let lookup = client
            .post(files)
            .json(&serde_json::json!({"hashes": []}))
            .build()
            .unwrap();
        let copy = copy_of(&lookup).unwrap();
        assert_eq!(copy.headers()["content-type"], "application/json");
        assert_eq!(
            copy.body().unwrap().as_bytes(),
            lookup.body().unwrap().as_bytes()
        );
        for url in [
            "https://api.modrinth.com/v2/project/test/version?game_versions=1.21.4&loaders=quilt",
            "https://api.curseforge.com/v1/mods/search?gameId=432&categoryIds=1&pageSize=10",
        ] {
            assert!(copy_of(&client.get(url).build().unwrap()).is_some());
        }
        assert!(copy_of(&client.delete(files).build().unwrap()).is_none());
        assert!(
            copy_of(
                &client
                    .post("https://api.modrinth.com/v2/project/foo")
                    .build()
                    .unwrap()
            )
            .is_none()
        );
        assert!(copy_of(&client.post(files).body("[]").build().unwrap()).is_some());
        let query = client
            .get("https://api.modrinth.com/v2/search?query=fabric")
            .build()
            .unwrap();
        assert_eq!(copy_of(&query).unwrap().url().query(), Some("query=fabric"));
    }

    #[test]
    fn finds_files_on_fallbacks() {
        assert_eq!(
            fallback_of("https://maven.neoforged.net/releases/net/neoforged/neoforge/a.jar")
                .as_deref(),
            Some("https://bmclapi2.bangbang93.com/maven/net/neoforged/neoforge/a.jar")
        );
        assert_eq!(
            fallback_of("https://resources.download.minecraft.net/ab/abcd").as_deref(),
            Some("https://bmclapi2.bangbang93.com/assets/ab/abcd")
        );
        assert_eq!(
            fallback_of("https://maven2.fabricmc.net/net/fabricmc/a.jar").as_deref(),
            Some("https://bmclapi2.bangbang93.com/maven/net/fabricmc/a.jar")
        );
        assert_eq!(
            fallback_of("https://api.modrinth.com/v2/project/abc").as_deref(),
            Some("https://mod.mcimirror.top/modrinth/v2/project/abc")
        );
        assert_eq!(fallback_of("https://example.com/a.jar"), None);
    }

    #[test]
    fn retry_after_understands_both_seconds_and_server_dates() {
        let response = |retry: &str| {
            ::http::Response::builder()
                .header("Date", "Sun, 06 Nov 1994 08:49:37 GMT")
                .header("Retry-After", retry)
                .body(Vec::new())
                .unwrap()
                .into()
        };
        assert_eq!(retry_after(&response("12")), Some(Duration::from_secs(12)));
        assert_eq!(
            retry_after(&response("Sun, 06 Nov 1994 08:49:40 GMT")),
            Some(Duration::from_secs(3))
        );
        assert_eq!(
            retry_after(&response("Sun, 06 Nov 1994 08:49:00 GMT")),
            Some(Duration::ZERO)
        );
        assert_eq!(retry_after(&response("later")), None);
    }

    fn answer(status: u16) -> Response {
        http::Response::builder()
            .status(status)
            .body(Vec::<u8>::new())
            .unwrap()
            .into()
    }

    fn sources(urls: &[&'static str]) -> Vec<(String, &'static str)> {
        urls.iter().map(|url| ((*url).to_owned(), *url)).collect()
    }

    #[tokio::test]
    async fn an_uncompressed_retry_still_obeys_the_original_body_limit() {
        let client = Client::builder().no_proxy().build().unwrap();
        let url = crate::test_http::retry_identity(
            "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 3\r\n\r\nbad",
            b"abcd",
        )
        .await;
        let result = checked_get_with_retry(&client, vec![url], None, |response| {
            read_body(&client, response, 3, "too large")
        })
        .await;
        assert!(matches!(
            result,
            Err(Error::NotTheFile {
                reason: "too large",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn retries_a_broken_compressed_index_without_compression() {
        check_index_retry(
            "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 3\r\n\r\nbad",
        )
        .await;
    }

    #[tokio::test]
    async fn retries_an_index_when_the_peer_closes_before_response_headers() {
        check_index_retry("").await;
    }

    async fn check_index_retry(first_reply: &'static str) {
        let url = crate::test_http::retry_identity(first_reply, b"[1]").await;
        let client = Client::builder().no_proxy().build().unwrap();
        let versions: Vec<u32> = get_json(&client, &url).await.unwrap();
        assert_eq!(versions, [1]);
    }

    #[tokio::test]
    async fn retries_the_first_profile_after_both_paths_failed() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let replies = tokio::spawn(async move {
            for (path, result) in [
                ("/record", "502 Bad Gateway"),
                ("/server/json", "504 Gateway Timeout"),
                ("/record", "200 OK"),
            ] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut bytes = [0; 1024];
                let n = socket.read(&mut bytes).await.unwrap();
                let request = String::from_utf8_lossy(&bytes[..n]);
                assert!(request.starts_with(&format!("GET {path} ")));
                let reply = format!(
                    "HTTP/1.1 {result}\r\nConnection: close\r\nContent-Length: 3\r\n\r\n[1]"
                );
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
        });
        let client = Client::builder().no_proxy().build().unwrap();
        let response = metadata_from(
            &client,
            vec![format!("{base}/record"), format!("{base}/server/json")],
            |bytes| Ok(serde_json::from_slice::<Vec<u32>>(&bytes)?),
        )
        .await
        .unwrap();
        assert_eq!(response, [1]);
        replies.await.unwrap();
    }

    #[tokio::test]
    async fn a_stalled_loader_profile_gets_a_fresh_connection() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/record", listener.local_addr().unwrap());
        let replies = tokio::spawn(async move {
            let (mut first, _) = listener.accept().await.unwrap();
            assert!(first.read(&mut [0; 1024]).await.unwrap() > 0);
            first
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\n[")
                .await
                .unwrap();
            let (mut second, _) = listener.accept().await.unwrap();
            let mut request = [0; 1024];
            let n = second.read(&mut request).await.unwrap();
            assert!(
                String::from_utf8_lossy(&request[..n])
                    .to_ascii_lowercase()
                    .contains("accept-encoding: identity")
            );
            second
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\n[1]")
                .await
                .unwrap();
        });
        let client = Client::builder().no_proxy().build().unwrap();
        let profile = metadata_from(&client, vec![url], |bytes| {
            Ok(serde_json::from_slice::<Vec<u32>>(&bytes)?)
        });
        let result = tokio::time::timeout(Duration::from_secs(8), profile)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result, [1]);
        replies.await.unwrap();
    }

    #[tokio::test]
    async fn malformed_metadata_does_not_win_with_http_ok() {
        let client = Client::builder().no_proxy().build().unwrap();
        let base = crate::test_http::serve(&[
            ("/invalid", b"[1,"),
            ("/different", b"[0]"),
            ("/valid", b"[1,2]"),
        ])
        .await;
        let sources = ["invalid", "different", "valid"].map(|path| format!("{base}/{path}"));
        let values = checked_get(&client, sources.to_vec(), None, |response| async {
            let bytes = read_metadata(&client, response).await?;
            let values: Vec<u8> = serde_json::from_slice(&bytes)?;
            if values.len() != 2 {
                return Err(Error::NotTheFile {
                    url: base.clone(),
                    reason: "wrong data",
                });
            }
            Ok(values)
        })
        .await
        .unwrap();
        assert_eq!(values, [1, 2]);
    }

    #[tokio::test(start_paused = true)]
    async fn switches_while_a_successful_response_is_still_being_read() {
        let start = tokio::time::Instant::now();
        let data = race_with(
            sources(&["https://slow-body.test/", "https://complete-body.test/"]),
            |url| async move { Ok(answer(if url.contains("slow") { 200 } else { 201 })) },
            |response| async move {
                if response.status() == StatusCode::OK {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                }
                Ok(response.status())
            },
        )
        .await
        .unwrap();
        assert_eq!(data, StatusCode::CREATED);
        assert_eq!(start.elapsed(), HEDGE_AFTER);
    }

    #[tokio::test(start_paused = true)]
    async fn a_retry_after_applies_to_the_other_path_on_the_same_host() {
        let result = race(
            sources(&[
                "https://quota.test/profile",
                "https://quota.test/record",
                "https://other.test/record",
            ]),
            |url| async move {
                match url {
                    "https://quota.test/profile" => Ok(http::Response::builder()
                        .status(429)
                        .header("Retry-After", "90")
                        .body(Vec::<u8>::new())
                        .unwrap()
                        .into()),
                    "https://other.test/record" => Ok(answer(200)),
                    _ => panic!("second request to a rate-limiting host"),
                }
            },
        )
        .await
        .unwrap();
        assert_eq!(result.status(), StatusCode::OK);
    }

    #[test]
    fn private_metadata_requests_and_log_origins_do_not_forward_secrets() {
        let signed = "https://piston-meta.mojang.com/game.json?sig=private";
        assert_eq!(sources_for(signed), [signed]);
        assert_eq!(
            host_of("https://user:pass@example.org?token=private"),
            "example.org"
        );
        assert_eq!(host_of("http://[::1]:8080/a#private"), "[::1]:8080");
    }

    #[tokio::test(start_paused = true)]
    async fn rejects_an_empty_source_list() {
        let result = race(sources(&[]), |_| async { Ok(answer(200)) }).await;
        assert!(matches!(result, Err(Error::NoDownloadSources)));
    }

    #[tokio::test(start_paused = true)]
    async fn asks_the_next_source_while_one_hangs() {
        let started = tokio::time::Instant::now();
        let response = race(
            sources(&["https://hangs.test/a", "https://quick.test/a"]),
            |url| async move {
                if url.contains("hangs") {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                }
                Ok(answer(200))
            },
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test(start_paused = true)]
    async fn moves_on_from_failing_hosts() {
        let response = race(
            sources(&["https://broken.test/a", "https://working.test/a"]),
            |url| async move { Ok(answer(if url.contains("broken") { 503 } else { 200 })) },
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(is_down("https://broken.test/b"));
        assert!(!is_down("https://working.test/b"));
    }

    #[tokio::test(start_paused = true)]
    async fn trusts_a_missing_file_only_upstream() {
        let fallback_missing = race(
            vec![
                (format!("{BMCLAPI}a"), 404),
                ("https://upstream.test/a".to_owned(), 200),
            ],
            |status| async move { Ok(answer(status)) },
        )
        .await
        .unwrap();
        assert_eq!(fallback_missing.status(), StatusCode::OK);

        let upstream_missing = race(
            vec![
                ("https://upstream.test/a".to_owned(), 404),
                (format!("{BMCLAPI}a"), 200),
            ],
            |status| async move { Ok(answer(status)) },
        )
        .await
        .unwrap();
        assert_eq!(upstream_missing.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test(start_paused = true)]
    async fn remembers_the_longest_requested_wait_when_every_source_fails() {
        let result = race(
            sources(&[
                "https://busy.test/",
                "https://later.test/",
                "https://lost.test/",
            ]),
            |url| async move {
                if url == "https://lost.test/" {
                    return Ok(answer(522));
                }
                Ok(http::Response::builder()
                    .status(429)
                    .header(
                        "Retry-After",
                        if url == "https://busy.test/" {
                            "120"
                        } else {
                            "1"
                        },
                    )
                    .body(Vec::<u8>::new())
                    .unwrap()
                    .into())
            },
        )
        .await;
        assert!(matches!(result, Err(Error::RetryAfter(wait)) if wait.as_secs() == 120));
    }

    #[tokio::test]
    async fn returns_the_last_failure_when_all_fail() {
        let response = race(
            sources(&["https://a.test/", "https://b.test/"]),
            |_| async { Ok(answer(500)) },
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }
}
