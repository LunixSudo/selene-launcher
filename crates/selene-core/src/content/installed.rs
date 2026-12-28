use super::{
    Content, ContentUpdate, FABRIC_API, InstalledFile, Issue, ProjectRef, QUILTED_FABRIC_API,
    Source, display_name, loader_for,
};
use crate::Result;
use crate::curseforge;
use crate::download::Progress;
use crate::instance::Instance;
use crate::loader::Loader;
use crate::modrinth::{self, DependencyType, Project, Target, Version};
use crate::mods::{self, ContentKind, ModFile, RemoteFile};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// File names are enough to browse offline. An update needs a successful version lookup.
pub(super) struct Inspection {
    pub files: Vec<InstalledFile>,
    pub versions: Result<HashMap<String, Version>>,
    instance: Instance,
}

/// A resource pack can depend on a mod. Check both for compatibility, but keep the mod out of the
/// list of resource pack updates.
#[derive(Default)]
struct Dependencies {
    enabled: HashSet<String>,
    disabled: HashSet<String>,
}

impl Dependencies {
    fn include(&mut self, files: &[ModFile], versions: &HashMap<String, Version>) {
        for file in files {
            if let Some(version) = versions.get(&file.sha1) {
                let set = if file.enabled {
                    &mut self.enabled
                } else {
                    &mut self.disabled
                };
                set.insert(version.project_id.clone());
            }
        }
    }

    fn unknown(&self, id: &str) -> bool {
        !self.enabled.contains(id) && !self.disabled.contains(id)
    }
}

impl Content<'_> {
    pub(super) async fn related_mods(
        &self,
        instance: &Instance,
        kind: ContentKind,
    ) -> Result<Vec<ModFile>> {
        if kind == ContentKind::Mod || instance.loader.is_none() {
            return Ok(Vec::new());
        }
        let game = self.instances.checked_game_dir(&instance.id)?;
        mods::list(&game, ContentKind::Mod).await
    }

    /// Query the selected catalog. Older clients omit the source to request both.
    pub async fn installed_projects(
        &self,
        instance_id: &str,
        kind: ContentKind,
        world: Option<&str>,
        source: Option<Source>,
    ) -> Result<HashMap<String, mods::FileRef>> {
        let game_dir = self.content_dir(instance_id, kind, world)?;
        let files = mods::list(&game_dir, kind).await?;
        let from_modrinth = async {
            if source == Some(Source::Curseforge) {
                return Ok(HashMap::new());
            }
            self.identify_files(&files).await
        };
        let from_curseforge = async {
            if source == Some(Source::Modrinth) || (source.is_none() && self.curseforge.is_none()) {
                return Ok(HashMap::new());
            }
            self.curseforge_matches(self.curseforge_api()?, &game_dir, kind, &files)
                .await
        };
        let (versions, matches) = tokio::try_join!(from_modrinth, from_curseforge)?;
        let mut installed = HashMap::new();
        for file in files {
            if let Some(version) = versions.get(&file.sha1) {
                installed
                    .entry(format!("modrinth:{}", version.project_id))
                    .or_insert_with(|| mods::FileRef::from(&file));
            }
            if let Some(id) = matches.get(&file.sha1) {
                installed
                    .entry(format!("curseforge:{id}"))
                    .or_insert_with(|| mods::FileRef::from(&file));
            }
        }
        Ok(installed)
    }

    /// Lists installed files, including names, icons and issues for files either catalog
    /// recognizes.
    pub async fn installed_content(
        &self,
        instance_id: &str,
        kind: ContentKind,
        world: Option<&str>,
    ) -> Result<Vec<InstalledFile>> {
        Ok(self.inspect(instance_id, kind, world).await?.files)
    }

    pub(super) async fn inspect(
        &self,
        instance_id: &str,
        kind: ContentKind,
        world: Option<&str>,
    ) -> Result<Inspection> {
        self.read_installed(instance_id, kind, world, None).await
    }

    /// Show local names first. The caller refreshes labels after displaying the checked list so a
    /// slow image server can't block the controls.
    pub async fn preview_installed_content(
        &self,
        instance_id: &str,
        kind: ContentKind,
        world: Option<&str>,
        preview: impl Fn(Vec<InstalledFile>) + Sync,
    ) -> Result<Vec<InstalledFile>> {
        Ok(self
            .read_installed(instance_id, kind, world, Some(&preview))
            .await?
            .files)
    }

    async fn read_installed(
        &self,
        instance_id: &str,
        kind: ContentKind,
        world: Option<&str>,
        preview: Option<&(dyn Fn(Vec<InstalledFile>) + Sync)>,
    ) -> Result<Inspection> {
        let instance = self.instances.require(instance_id).await?;
        let game_dir = self.content_dir(instance_id, kind, world)?;
        let loader = instance.loader.as_ref().map(|version| version.loader);
        let files = mods::list_for_loader(&game_dir, kind, loader).await?;
        if let Some(send) = preview
            && !files.is_empty()
        {
            send(self.cache.labels.preview(&self.dirs.root, &files).await);
        }
        // Keep the list usable offline if the lookup fails.
        let lookup = self.identify_files(&files).await;
        let empty = HashMap::new();
        let versions = lookup.as_ref().unwrap_or(&empty);

        let mut dependencies = Dependencies::default();
        dependencies.include(&files, versions);
        // Check other folders only if the list still has unresolved dependencies or conflicts.
        let unresolved = versions.values().flat_map(|v| &v.dependencies).any(|dep| {
            matches!(
                dep.dependency_type,
                DependencyType::Required | DependencyType::Incompatible
            ) && dep
                .project_id
                .as_deref()
                .is_some_and(|id| dependencies.unknown(id))
        });
        if unresolved
            && let Ok(mods) = self.related_mods(&instance, kind).await
            && !mods.is_empty()
            && let Ok(identified) = self.identify_files(&mods).await
        {
            dependencies.include(&mods, &identified);
        }

        let mut project_ids: Vec<String> = versions
            .values()
            .flat_map(|version| {
                std::iter::once(version.project_id.clone()).chain(
                    version
                        .dependencies
                        .iter()
                        .filter(|dependency| {
                            matches!(dependency.dependency_type, DependencyType::Required)
                        })
                        .filter_map(|dependency| dependency.project_id.clone()),
                )
            })
            .collect();
        project_ids.sort();
        project_ids.dedup();
        if preview.is_some() {
            project_ids.retain(|id| !dependencies.enabled.contains(id));
        }
        // Try CurseForge for files Modrinth didn't recognize.
        let unknown: Vec<ModFile> = files
            .iter()
            .filter(|file| self.curseforge.is_some() && !versions.contains_key(&file.sha1))
            .cloned()
            .collect();
        let (projects, curseforge_files) = tokio::join!(
            modrinth::projects(self.client, &project_ids),
            self.curseforge_projects(&game_dir, kind, &unknown, preview.is_none())
        );
        let projects: HashMap<String, Project> = projects
            .unwrap_or_default()
            .into_iter()
            .map(|project| (project.id.clone(), project))
            .collect();

        let mut installed = describe_files(
            &instance,
            kind,
            files,
            versions,
            &projects,
            &curseforge_files,
            &dependencies,
        );
        settle_duplicates(&game_dir, kind, &mut installed, versions).await;
        if preview.is_some() && !installed.is_empty() {
            self.cache.labels.apply(&mut installed).await;
        }
        installed.sort_by_cached_key(|installed| display_name(installed).to_lowercase());
        Ok(Inspection {
            files: installed,
            versions: lookup,
            instance,
        })
    }

    pub async fn unfit_mods(&self, instance_id: &str) -> Vec<String> {
        self.installed_content(instance_id, ContentKind::Mod, None)
            .await
            .unwrap_or_default()
            .iter()
            .filter(|installed| installed.file.enabled && installed.fits_version == Some(false))
            .map(|installed| display_name(installed).to_owned())
            .collect()
    }

    async fn curseforge_projects(
        &self,
        game_dir: &Path,
        kind: ContentKind,
        files: &[ModFile],
        load_details: bool,
    ) -> HashMap<String, (u32, Option<curseforge::Mod>)> {
        let Some(curseforge) = self.curseforge else {
            return HashMap::new();
        };
        if files.is_empty() {
            return HashMap::new();
        }
        // We can still show local file names offline.
        let Ok(matches) = self
            .curseforge_matches(curseforge, game_dir, kind, files)
            .await
        else {
            return HashMap::new();
        };
        if !load_details {
            return matches
                .into_iter()
                .map(|(hash, id)| (hash, (id, None)))
                .collect();
        }
        let ids: Vec<u32> = matches.values().copied().collect();
        let info: HashMap<u32, curseforge::Mod> = curseforge
            .mods(&ids)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|found| (found.id, found))
            .collect();
        matches
            .into_iter()
            .map(|(sha1, id)| (sha1, (id, info.get(&id).cloned())))
            .collect()
    }

    pub async fn set_content_enabled(
        &self,
        instance_id: &str,
        kind: ContentKind,
        world: Option<&str>,
        file_name: &str,
        enabled: bool,
    ) -> Result<()> {
        let game_dir = self.content_dir(instance_id, kind, world)?;
        if enabled && kind == ContentKind::Mod {
            let instance = self.instances.require(instance_id).await?;
            let loader = instance.loader.map(|version| version.loader);
            return enable_without_twins(&game_dir, file_name, loader).await;
        }
        mods::set_enabled(&game_dir, kind, file_name, enabled).await
    }

    pub async fn remove_content(
        &self,
        instance_id: &str,
        kind: ContentKind,
        world: Option<&str>,
        file: mods::FileRef,
        recycle: impl FnOnce(&Path) -> std::io::Result<()> + Send + 'static,
    ) -> Result<()> {
        let game_dir = self.content_dir(instance_id, kind, world)?;
        mods::remove(&game_dir, kind, file, recycle).await
    }

    /// The open list already tried to identify these files. Missing results mean that lookup
    /// failed. We can't assume everything is up to date.
    pub async fn count_content_updates(
        &self,
        instance_id: &str,
        kind: ContentKind,
        hashes: Option<&[String]>,
        preview: Option<impl FnOnce(Vec<InstalledFile>)>,
    ) -> Result<Option<usize>> {
        let instance = self.instances.require(instance_id).await?;
        let game_dir = self.content_dir(instance_id, kind, None)?;
        let current = if let Some(hashes) = hashes {
            let Some(known) = modrinth::cached_versions(hashes) else {
                return Ok(None);
            };
            known
        } else {
            let files = mods::list(&game_dir, kind).await?;
            if let Some(send) = preview {
                let mut rows = self.cache.labels.preview(&self.dirs.root, &files).await;
                // Nearby tabs only need enough rows to fill the first screen.
                rows.truncate(24);
                send(rows);
            }
            self.identify_files(&files).await?
        };
        Ok(Some(
            self.available_updates(&instance, kind, &current)
                .await?
                .len(),
        ))
    }

    async fn identify_files(&self, files: &[ModFile]) -> Result<HashMap<String, Version>> {
        let hashes: Vec<_> = files.iter().map(|file| file.sha1.clone()).collect();
        modrinth::versions_by_hash(self.client, &hashes).await
    }

    pub async fn check_updates(
        &self,
        instance_id: &str,
        kind: ContentKind,
        world: Option<&str>,
    ) -> Result<Vec<ContentUpdate>> {
        let inspection = self.inspect(instance_id, kind, world).await?;
        let updates = self
            .available_updates(&inspection.instance, kind, &inspection.versions?)
            .await?;
        Ok(inspection
            .files
            .into_iter()
            .filter_map(|file| {
                let update = updates.get(&file.file.sha1)?;
                Some(ContentUpdate {
                    title: display_name(&file).to_owned(),
                    file_name: file.file.file_name,
                    from: file.version_number,
                    to: update.version_number.clone(),
                })
            })
            .collect())
    }

    pub async fn update_all(
        &self,
        instance_id: &str,
        kind: ContentKind,
        world: Option<&str>,
        report: impl Fn(Progress) + Sync,
    ) -> Result<u32> {
        let game_dir = self.content_dir(instance_id, kind, world)?;
        let instance = self.instances.require(instance_id).await?;
        let files = mods::list(&game_dir, kind).await?;
        let current = self.identify_files(&files).await?;
        let updates = self.available_updates(&instance, kind, &current).await?;
        let swaps: Vec<(ModFile, RemoteFile)> = files
            .into_iter()
            .filter_map(|file| {
                let remote = updates.get(&file.sha1)?.remote_file()?;
                Some((file, remote))
            })
            .collect();
        if swaps.is_empty() {
            return Ok(0);
        }
        mods::replace_all(self.client, &game_dir, kind, &swaps, report).await?;
        self.follow_renames(instance_id, kind, world, &swaps)
            .await?;
        Ok(u32::try_from(swaps.len()).unwrap_or(u32::MAX))
    }

    async fn available_updates(
        &self,
        instance: &Instance,
        kind: ContentKind,
        current: &HashMap<String, Version>,
    ) -> Result<HashMap<String, Version>> {
        let target = Target::new(kind, &instance.version, loader_for(instance, kind)?);
        let mut updates = modrinth::updates_by_hash(self.client, current, target).await?;
        // Never replace a newer beta with an older stable release.
        updates.retain(|sha1, update| {
            current.get(sha1).is_some_and(|installed| {
                update.id != installed.id && update.date_published >= installed.date_published
            })
        });
        Ok(updates)
    }
}

fn describe_files(
    instance: &Instance,
    kind: ContentKind,
    files: Vec<ModFile>,
    versions: &HashMap<String, Version>,
    projects: &HashMap<String, Project>,
    curseforge_files: &HashMap<String, (u32, Option<curseforge::Mod>)>,
    dependencies: &Dependencies,
) -> Vec<InstalledFile> {
    let installed_ids = &dependencies.enabled;
    let loader = instance.loader.as_ref().map(|loader| loader.loader);
    let satisfied = |project_id: &str| {
        let fabric_api = project_id == FABRIC_API || project_id == QUILTED_FABRIC_API;
        installed_ids.contains(project_id)
            // A mod for several loaders may list Fabric API even though only its Fabric build needs
            // it.
            || (fabric_api && matches!(loader, Some(Loader::Forge | Loader::NeoForge)))
            || (project_id == FABRIC_API
                && loader == Some(Loader::Quilt)
                && installed_ids.contains(QUILTED_FABRIC_API))
    };
    let target = Target::new(kind, &instance.version, loader);
    let fits = |version: &Version| {
        (kind != ContentKind::Mod || loader.is_some()) && target.accepts(version)
    };
    let local_names: HashMap<_, _> = files
        .iter()
        .filter_map(|file| {
            let id = &versions.get(&file.sha1)?.project_id;
            if projects.contains_key(id) {
                return None;
            }
            let name = file.local_title.as_ref().unwrap_or(&file.file_name);
            Some((id.as_str(), name.clone()))
        })
        .collect();
    let title_of = |project_id: &str| {
        projects
            .get(project_id)
            .map(|project| &project.title)
            .or_else(|| local_names.get(project_id))
            .cloned()
            .unwrap_or_else(|| project_id.to_owned())
    };

    files
        .into_iter()
        .map(|file| {
            if let Some(version) = versions.get(&file.sha1) {
                let project = projects.get(&version.project_id);
                let issues = if file.enabled {
                    issues(version, &satisfied, dependencies, &title_of)
                } else {
                    Vec::new()
                };
                return InstalledFile {
                    title: project
                        .map(|project| project.title.clone())
                        .or_else(|| file.local_title.clone()),
                    icon_url: project.and_then(|project| project.icon_url.clone()),
                    version_number: Some(version.version_number.clone()),
                    project: Some(ProjectRef {
                        source: Source::Modrinth,
                        id: version.project_id.clone(),
                    }),
                    issues,
                    fits_version: Some(fits(version)),
                    file,
                };
            }
            let matched = curseforge_files.get(&file.sha1);
            let found = matched.and_then(|(_, details)| details.as_ref());
            InstalledFile {
                title: found
                    .map(|found| found.name.clone())
                    .or_else(|| file.local_title.clone()),
                icon_url: found
                    .and_then(|found| found.logo.as_ref().map(|logo| logo.thumbnail_url.clone())),
                version_number: None,
                project: matched.map(|(id, _)| ProjectRef {
                    source: Source::Curseforge,
                    id: id.to_string(),
                }),
                issues: Vec::new(),
                fits_version: None,
                file,
            }
        })
        .collect()
}

/// Matches files by catalog project or by the mod ID read by the loader.
fn identity(file: &InstalledFile) -> impl Iterator<Item = String> + '_ {
    let project = file
        .project
        .iter()
        .map(|project| format!("{:?}:{}", project.source, project.id));
    let ids = file.file.mod_ids.iter().map(|id| format!("id:{id}"));
    project.chain(ids)
}

/// Groups enabled files that share a project or mod ID.
fn enabled_twins(installed: &[InstalledFile]) -> Vec<Vec<usize>> {
    let mut owners: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, file) in installed.iter().enumerate() {
        if file.file.enabled {
            for key in identity(file) {
                owners.entry(key).or_default().push(index);
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = owners
        .into_values()
        .filter(|indices| indices.len() > 1)
        .collect();
    for group in &mut groups {
        group.sort_unstable();
        group.dedup();
    }
    groups.sort();
    groups.dedup();
    groups
}

/// Minecraft won't start with duplicate mods. Keep the newest copy enabled. Use release dates if
/// the catalog knows every copy, or file arrival times otherwise.
async fn keep_newest_duplicates(
    game_dir: &Path,
    installed: &mut [InstalledFile],
    versions: &HashMap<String, Version>,
) {
    for group in enabled_twins(installed) {
        let released = |index: usize| {
            versions
                .get(&installed[index].file.sha1)
                .and_then(|version| version.date_published)
        };
        let by_release = group.iter().all(|&index| released(index).is_some());
        let Some(&newest) = group.iter().max_by_key(|&&index| {
            if by_release {
                (released(index), None)
            } else {
                (None, installed[index].file.modified)
            }
        }) else {
            continue;
        };
        for index in group.into_iter().filter(|&index| index != newest) {
            let file = &mut installed[index].file;
            if !file.enabled {
                continue;
            }
            match mods::set_enabled(game_dir, ContentKind::Mod, &file.file_name, false).await {
                Ok(()) => {
                    file.enabled = false;
                    file.file_name = format!("{}{}", file.file_name, mods::DISABLED_SUFFIX);
                    installed[index].issues.clear();
                }
                Err(err) => log::warn!("could not switch off {}: {err}", file.file_name),
            }
        }
    }
}

async fn settle_duplicates(
    game_dir: &Path,
    kind: ContentKind,
    installed: &mut [InstalledFile],
    versions: &HashMap<String, Version>,
) {
    if kind == ContentKind::Mod {
        keep_newest_duplicates(game_dir, installed, versions).await;
    }
    mark_duplicates(installed);
}

/// Flags enabled files that share a project or mod ID with another enabled file.
fn mark_duplicates(installed: &mut [InstalledFile]) {
    let mut twins: Vec<(usize, String)> = Vec::new();
    for group in enabled_twins(installed) {
        for &index in &group {
            for &other in group.iter().filter(|&&other| other != index) {
                twins.push((index, installed[other].file.file_name.clone()));
            }
        }
    }
    twins.sort();
    twins.dedup();
    for (index, title) in twins {
        installed[index].issues.push(Issue::Duplicate { title });
    }
}

/// Conflicts and missing or disabled dependencies based on this Modrinth version.
fn issues(
    version: &modrinth::Version,
    satisfied: &impl Fn(&str) -> bool,
    installed: &Dependencies,
    title_of: &impl Fn(&str) -> String,
) -> Vec<Issue> {
    version
        .dependencies
        .iter()
        .filter_map(|dependency| {
            let id = dependency.project_id.as_deref()?;
            match dependency.dependency_type {
                DependencyType::Required if !satisfied(id) && installed.disabled.contains(id) => {
                    Some(Issue::DisabledDependency {
                        title: title_of(id),
                    })
                }
                DependencyType::Required if !satisfied(id) => Some(Issue::Requires {
                    title: title_of(id),
                    project: ProjectRef {
                        source: Source::Modrinth,
                        id: id.to_owned(),
                    },
                }),
                DependencyType::Incompatible if installed.enabled.contains(id) => {
                    Some(Issue::ConflictsWith {
                        title: title_of(id),
                    })
                }
                _ => None,
            }
        })
        .collect()
}

/// Enabling one copy disables the others. That way a player can switch back to an older version and
/// keep it enabled.
async fn enable_without_twins(
    game_dir: &Path,
    file_name: &str,
    loader: Option<Loader>,
) -> Result<()> {
    let files = mods::list_for_loader(game_dir, ContentKind::Mod, loader).await?;
    let chosen = files
        .iter()
        .find(|file| file.file_name == file_name)
        .or_else(|| {
            files
                .iter()
                .find(|file| mods::base_name(&file.file_name) == mods::base_name(file_name))
        })
        .ok_or(crate::Error::ContentChanged)?;
    let twins = files
        .iter()
        .filter(|file| {
            file.enabled
                && file.file_name != chosen.file_name
                && file.mod_ids.iter().any(|id| chosen.mod_ids.contains(id))
        })
        .map(|file| (file.file_name.as_str(), false));
    let switches = twins.chain([(chosen.file_name.as_str(), true)]);
    mods::set_enabled_many(game_dir, ContentKind::Mod, switches).await
}
