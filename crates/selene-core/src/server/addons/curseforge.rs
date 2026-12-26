use std::collections::{HashSet, VecDeque};
use std::path::Path;

use reqwest::Client;

use super::{
    Addon, AddonFile, Engine, Server, addons, directory, install_files, invalid, jar_name,
};
use crate::Result;
use crate::curseforge::{self, CurseForge, File};
use crate::loader::Loader;
use crate::mods::ContentKind;

const REQUIRED: u32 = 3;
const INCOMPATIBLE: u32 = 5;

impl Server {
    pub(crate) fn curseforge_target(&self) -> Result<(u32, Option<Loader>)> {
        match self.engine {
            Engine::Paper | Engine::Purpur => Ok((curseforge::BUKKIT_PLUGINS, None)),
            Engine::Vanilla => Err(invalid("noAddons")),
            engine => Ok((curseforge::class_id(ContentKind::Mod), engine.loader())),
        }
    }

    pub(super) fn accepts(&self, file: &File, project: u32) -> bool {
        let has = |tag: &str| {
            file.game_versions
                .iter()
                .any(|s| s.eq_ignore_ascii_case(tag))
        };
        file.mod_id == project
            && file.release_type == 1
            && !file.is_server_pack
            && jar_name(&file.file_name)
            && has(&self.version)
            && (self.engine.plugins()
                || self
                    .addon_target()
                    .is_ok_and(|target| target.loaders.iter().any(|tag| has(tag))))
            && !file.client_only()
    }
}

#[derive(Default)]
struct Installed {
    replacing: Option<File>,
    enabled: HashSet<u32>,
    disabled: HashSet<u32>,
    conflicts: HashSet<u32>,
}

async fn installed(
    api: &CurseForge,
    files: &[Addon],
    update: Option<&super::Update>,
) -> Result<Installed> {
    let fingerprints = files
        .iter()
        .filter_map(|f| f.fingerprint)
        .collect::<Vec<_>>();
    let known = api.files_by_fingerprint(&fingerprints).await?;
    let mut found = Installed::default();
    let ids = known.values().map(|f| f.file_id).collect::<Vec<_>>();
    let versions = api.files(&ids).await?;
    for addon in files {
        let Some(info) = addon.fingerprint.and_then(|print| known.get(&print)) else {
            continue;
        };
        let Some(file) = versions.iter().find(|f| {
            f.id == info.file_id
                && f.mod_id == info.mod_id
                && f.sha1()
                    .is_some_and(|s| s.eq_ignore_ascii_case(&addon.sha1))
        }) else {
            continue;
        };
        if !addon.enabled {
            found.disabled.insert(info.mod_id);
        } else if update.is_some_and(|u| &u.file == addon && u.project == info.mod_id.to_string()) {
            found.replacing = Some(file.clone());
        } else {
            found.enabled.insert(info.mod_id);
            found.conflicts.extend(conflicts(file));
        }
    }
    if update.is_some() && found.replacing.is_none() {
        return Err(invalid("staleAddon"));
    }
    Ok(found)
}

fn conflicts(file: &File) -> impl Iterator<Item = u32> {
    file.dependencies
        .iter()
        .filter(|dep| dep.relation_type == INCOMPATIBLE)
        .map(|dep| dep.mod_id)
}

async fn resolve(
    api: &CurseForge,
    server: &Server,
    project: u32,
    mut known: Installed,
    update: Option<&super::Update>,
) -> Result<Vec<AddonFile>> {
    let (class, loader) = server.curseforge_target()?;
    if known.enabled.contains(&project) {
        return Err(invalid("alreadyInstalled"));
    }
    let mut queue = VecDeque::from([project]);
    let mut plan = Vec::new();
    while let Some(id) = queue.pop_front() {
        if known.enabled.contains(&id) {
            continue;
        }
        if known.disabled.contains(&id) {
            return Err(invalid("addonDisabled"));
        }
        if plan.len() >= 128 || known.conflicts.contains(&id) {
            return Err(invalid("dependencyConflict"));
        }
        let (info, versions) = tokio::try_join!(api.mod_info(id), async {
            if update.is_some() {
                api.compatible_files(id, &server.version, loader).await
            } else {
                api.install_files(id, &server.version, loader).await
            }
        })?;
        if info.id != id || info.class_id != Some(class) {
            return Err(invalid("incompatibleAddon"));
        }
        let file = versions
            .into_iter()
            .find(|file| server.accepts(file, id))
            .ok_or_else(|| invalid("incompatibleAddon"))?;
        if id == project
            && let Some(u) = update
        {
            let old = known
                .replacing
                .as_ref()
                .ok_or_else(|| invalid("staleAddon"))?;
            if file.id.to_string() != u.release || !super::inventory::newer_curseforge(old, &file) {
                return Err(invalid("staleAddon"));
            }
        }
        if conflicts(&file).any(|other| known.enabled.contains(&other)) {
            return Err(invalid("dependencyConflict"));
        }
        known.conflicts.extend(conflicts(&file));
        known.enabled.insert(id);
        queue.extend(
            file.dependencies
                .iter()
                .filter(|d| d.relation_type == REQUIRED)
                .map(|d| d.mod_id),
        );
        if file.download_url.is_none() {
            return Err(invalid("manualDownload"));
        }
        plan.push(AddonFile {
            version: None,
            id: id.to_string(),
            title: info.name,
            file: file.remote_file().ok_or_else(|| invalid("invalidAddon"))?,
        });
    }
    Ok(plan)
}

pub async fn install_curseforge_addon(
    client: &Client,
    api: Option<&CurseForge>,
    server: &Server,
    dir: &Path,
    key: &str,
) -> Result<String> {
    install(client, api, server, dir, key, None).await
}

pub(super) async fn install(
    client: &Client,
    api: Option<&CurseForge>,
    server: &Server,
    dir: &Path,
    key: &str,
    update: Option<&super::Update>,
) -> Result<String> {
    let path = directory(server, dir).await?;
    let files = addons(server, dir).await?;
    let selected = plan(api, server, &files, key, update).await?;
    let downloads = selected.into_iter().map(|item| item.file).collect();
    install_files(
        client,
        server,
        &path,
        downloads,
        update.map(|u| &u.file),
        None,
    )
    .await
}

pub(super) async fn plan(
    api: Option<&CurseForge>,
    server: &Server,
    files: &[Addon],
    key: &str,
    update: Option<&super::Update>,
) -> Result<Vec<AddonFile>> {
    let api = api.ok_or_else(|| invalid("curseforgeUnavailable"))?;
    let project = key
        .parse::<u32>()
        .ok()
        .filter(|id| *id != 0)
        .ok_or_else(|| invalid("invalidAddon"))?;
    let known = installed(api, files, update).await?;
    resolve(api, server, project, known, update).await
}
