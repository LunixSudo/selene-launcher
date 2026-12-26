use std::time::Duration;

use futures_util::TryFutureExt;
use reqwest::{Client, Method, Request, RequestBuilder, Response};
use serde::de::DeserializeOwned;

use super::{
    api_requests, body, race_with, requested_wait, retry_delay, send_request, with_idle_timeout,
};
use crate::{Error, Result};

mod memo;
pub(crate) use memo::CatalogMemo;

const FIRST_IDLE: Duration = Duration::from_secs(6);
const RETRY_IDLE: Duration = Duration::from_secs(12);

pub(crate) async fn catalog_json<T: DeserializeOwned>(
    client: &Client,
    request: RequestBuilder,
) -> Result<T> {
    let request = request.build()?;
    let retry = if request.method() == Method::GET {
        request.try_clone()
    } else {
        None
    };
    match fetch(client, request, FIRST_IDLE).await {
        Ok(value) => Ok(value),
        Err(error) => {
            let Some((request, delay)) = retry.zip(retry_delay(&error)) else {
                return Err(error);
            };
            tokio::time::sleep(delay).await;
            fetch(&super::retry_client()?, request, RETRY_IDLE).await
        }
    }
}

async fn fetch<T: DeserializeOwned>(
    client: &Client,
    request: Request,
    idle: Duration,
) -> Result<T> {
    if request.method() == Method::GET {
        race_with(
            api_requests(request),
            |req| with_idle_timeout(Some(idle), client.execute(req).map_err(Error::from)),
            |response| decode(client, response, Some(idle)),
        )
        .await
    } else {
        decode(client, send_request(client, request).await?, None).await
    }
}

async fn decode<T: DeserializeOwned>(
    client: &Client,
    response: Response,
    idle: Option<Duration>,
) -> Result<T> {
    if let Some(wait) = requested_wait(&response) {
        return Err(Error::RetryAfter(wait));
    }
    let bytes = body::read_catalog(client, response, idle).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

#[cfg(test)]
mod tests;
