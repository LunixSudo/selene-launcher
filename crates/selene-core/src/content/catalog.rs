use super::{
    CatalogHit, CatalogPage, CategoryTag, Content, ProjectPage, ProjectRef, ProjectVersion, Source,
    channel, curseforge_id, curseforge_loader, loader_for, modrinth_section,
};
use crate::curseforge;
use crate::modrinth::{self, SearchQuery, Target};
use crate::mods::{self, CatalogSort, ContentKind, RemoteFile};
use crate::{Error, Result};
use jiff::tz::Offset;

const PAGE_SIZE: u32 = 20;

fn modrinth_replacement(
    project_id: &str,
    version_id: &str,
    installed: Option<&modrinth::Version>,
    selected: &modrinth::Version,
) -> Result<RemoteFile> {
    if installed.is_none_or(|old| old.project_id != project_id)
        || selected.project_id != project_id
        || selected.id != version_id
    {
        return Err(Error::NoCompatibleVersion);
    }
    selected.remote_file().ok_or(Error::NoCompatibleVersion)
}

fn curseforge_replacement(
    project_id: u32,
    file_id: u32,
    installed: Option<&curseforge::KnownFile>,
    files: &[curseforge::File],
) -> Result<RemoteFile> {
    if installed.is_none_or(|old| old.mod_id != project_id) {
        return Err(Error::NoCompatibleVersion);
    }
    files
        .iter()
        .find(|file| file.id == file_id && file.mod_id == project_id)
        .and_then(curseforge::File::remote_file)
        .ok_or(Error::NoCompatibleVersion)
}

pub struct Search<'a> {
    pub source: Source,
    pub text: &'a str,
    pub categories: &'a [String],
    pub sort: CatalogSort,
    pub page: u32,
}

fn offset(page: u32) -> Result<u32> {
    page.checked_mul(PAGE_SIZE)
        .ok_or(Error::NoCompatibleVersion)
}

impl CatalogPage {
    fn modrinth(results: modrinth::SearchResults, section: &str, offset: u32) -> Self {
        Self {
            has_more: results.total_hits.saturating_sub(offset) > PAGE_SIZE,
            hits: results
                .hits
                .into_iter()
                .map(|hit| CatalogHit {
                    source: Source::Modrinth,
                    page_url: format!("https://modrinth.com/{section}/{}", hit.slug),
                    id: hit.project_id,
                    title: hit.title,
                    description: hit.description,
                    author: hit.author,
                    icon_url: hit.icon_url,
                    downloads: hit.downloads,
                })
                .collect(),
        }
    }

    fn curseforge(results: curseforge::SearchResults, offset: u32) -> Self {
        Self {
            has_more: results.total.saturating_sub(offset) > PAGE_SIZE,
            hits: results
                .mods
                .into_iter()
                .map(|found| CatalogHit {
                    source: Source::Curseforge,
                    id: found.id.to_string(),
                    author: found
                        .authors
                        .into_iter()
                        .next()
                        .map(|author| author.name)
                        .unwrap_or_default(),
                    icon_url: found.logo.map(|logo| logo.thumbnail_url),
                    downloads: found.download_count,
                    page_url: found.links.website_url,
                    title: found.name,
                    description: found.summary,
                })
                .collect(),
        }
    }
}

pub async fn search_server_addons(
    client: &reqwest::Client,
    curseforge: Option<&curseforge::CurseForge>,
    server: &crate::server::Server,
    source: Source,
    text: &str,
    page: u32,
) -> Result<CatalogPage> {
    let target = server.addon_target()?;
    let offset = offset(page)?;
    let text = text.trim();
    let sort = if text.is_empty() {
        CatalogSort::Downloads
    } else {
        CatalogSort::Relevance
    };
    let kind = ContentKind::Mod;
    match source {
        Source::Modrinth => {
            let results = modrinth::search_server(
                client,
                &SearchQuery {
                    text,
                    kind,
                    target,
                    categories: &[],
                    sort,
                    offset,
                    limit: PAGE_SIZE,
                },
            )
            .await?;
            let section = if server.engine.plugins() {
                "plugin"
            } else {
                "mod"
            };
            Ok(CatalogPage::modrinth(results, section, offset))
        }
        Source::Curseforge => {
            let api =
                curseforge.ok_or_else(|| Error::Server("curseforgeUnavailable".to_owned()))?;
            let (class, loader) = server.curseforge_target()?;
            let results = api
                .search_server(
                    &curseforge::SearchQuery {
                        text,
                        kind,
                        game_version: &server.version,
                        loader,
                        categories: &[],
                        sort,
                        offset,
                        limit: PAGE_SIZE,
                    },
                    class,
                )
                .await?;
            Ok(CatalogPage::curseforge(results, offset))
        }
    }
}

impl Content<'_> {
    pub async fn search_catalog(
        &self,
        instance_id: &str,
        kind: ContentKind,
        query: Search<'_>,
    ) -> Result<CatalogPage> {
        let instance = self.instances.require(instance_id).await?;
        let loader = loader_for(&instance, kind)?;
        let offset = offset(query.page)?;
        match query.source {
            Source::Modrinth => {
                let results = modrinth::search(
                    self.client,
                    &SearchQuery {
                        text: query.text,
                        kind,
                        target: Target::new(kind, &instance.version, loader),
                        categories: query.categories,
                        sort: query.sort,
                        offset,
                        limit: PAGE_SIZE,
                    },
                )
                .await?;
                Ok(CatalogPage::modrinth(
                    results,
                    modrinth_section(kind),
                    offset,
                ))
            }
            Source::Curseforge => {
                let categories = query
                    .categories
                    .iter()
                    .map(|id| curseforge_id(id))
                    .collect::<Result<Vec<_>>>()?;
                let results = self
                    .curseforge_api()?
                    .search(&curseforge::SearchQuery {
                        text: query.text,
                        kind,
                        game_version: &instance.version,
                        loader,
                        categories: &categories,
                        sort: query.sort,
                        offset,
                        limit: PAGE_SIZE,
                    })
                    .await?;
                Ok(CatalogPage::curseforge(results, offset))
            }
        }
    }

    pub async fn search_modpacks(
        &self,
        source: Source,
        query: &str,
        game_version: Option<&str>,
        sort: CatalogSort,
        page: u32,
    ) -> Result<CatalogPage> {
        let offset = offset(page)?;
        match source {
            Source::Modrinth => {
                let results = modrinth::search_modpacks(
                    self.client,
                    query,
                    game_version,
                    sort,
                    offset,
                    PAGE_SIZE,
                )
                .await?;
                Ok(CatalogPage::modrinth(results, "modpack", offset))
            }
            Source::Curseforge => {
                let results = self
                    .curseforge_api()?
                    .search_modpacks(query, game_version, sort, offset, PAGE_SIZE)
                    .await?;
                Ok(CatalogPage::curseforge(results, offset))
            }
        }
    }

    pub async fn catalog_categories(
        &self,
        kind: ContentKind,
        source: Source,
    ) -> Result<Vec<CategoryTag>> {
        let mut tags: Vec<CategoryTag> = match source {
            Source::Modrinth => modrinth::categories(self.client, kind)
                .await?
                .into_iter()
                .map(|category| CategoryTag {
                    id: category.name.clone(),
                    name: category.name,
                })
                .collect(),
            Source::Curseforge => self
                .curseforge_api()?
                .categories(kind)
                .await?
                .into_iter()
                .map(|category| CategoryTag {
                    id: category.id.to_string(),
                    name: category.name,
                })
                .collect(),
        };
        tags.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(tags)
    }

    /// Versions of a project that run on this instance, newest first.
    pub async fn project_versions(
        &self,
        instance_id: &str,
        kind: ContentKind,
        project: &ProjectRef,
    ) -> Result<Vec<ProjectVersion>> {
        let instance = self.instances.require(instance_id).await?;
        let loader = loader_for(&instance, kind)?;
        match project.source {
            Source::Modrinth => {
                let target = Target::new(kind, &instance.version, loader);
                Ok(
                    modrinth::compatible_versions(self.client, &project.id, target)
                        .await?
                        .into_iter()
                        .map(|version| ProjectVersion {
                            channel: channel(&version.version_type),
                            id: version.id,
                            name: version.name,
                            version_number: version.version_number,
                            published: version
                                .date_published
                                .map(|date| date.display_with_offset(Offset::UTC).to_string()),
                            changelog: version.changelog,
                        })
                        .collect(),
                )
            }
            Source::Curseforge => Ok(self
                .curseforge_api()?
                .compatible_files(
                    curseforge_id(&project.id)?,
                    &instance.version,
                    curseforge_loader(kind, loader),
                )
                .await?
                .into_iter()
                .map(|file| ProjectVersion {
                    id: file.id.to_string(),
                    version_number: file.display_name.clone(),
                    name: file.display_name,
                    published: file.file_date,
                    channel: match file.release_type {
                        2 => "beta",
                        3 => "alpha",
                        _ => "release",
                    },
                    changelog: None,
                })
                .collect()),
        }
    }

    pub async fn curseforge_changelog(&self, project_id: &str, file_id: &str) -> Result<String> {
        self.curseforge_api()?
            .changelog(curseforge_id(project_id)?, curseforge_id(file_id)?)
            .await
    }

    /// Swaps an installed file for a chosen version of the same project, older or newer.
    pub async fn install_version(
        &self,
        instance_id: &str,
        kind: ContentKind,
        world: Option<&str>,
        project: &ProjectRef,
        version_id: &str,
        file_name: &str,
    ) -> Result<()> {
        let game_dir = self.content_dir(instance_id, kind, world)?;
        let old = mods::list(&game_dir, kind)
            .await?
            .into_iter()
            .find(|file| file.file_name == file_name)
            .ok_or(Error::NoCompatibleVersion)?;
        // The file on disk may have changed since the user opened the dialog.
        let remote = match project.source {
            Source::Modrinth => {
                let (installed, selected) = tokio::try_join!(
                    modrinth::versions_by_hash(self.client, std::slice::from_ref(&old.sha1)),
                    modrinth::version(self.client, version_id)
                )?;
                modrinth_replacement(&project.id, version_id, installed.get(&old.sha1), &selected)?
            }
            Source::Curseforge => {
                let api = self.curseforge_api()?;
                let project_id = curseforge_id(&project.id)?;
                let file_id = curseforge_id(version_id)?;
                let fingerprint = self.curseforge_fingerprint(&game_dir, kind, &old).await?;
                let (installed, files) = tokio::try_join!(
                    api.files_by_fingerprint(std::slice::from_ref(&fingerprint)),
                    api.files(std::slice::from_ref(&file_id))
                )?;
                curseforge_replacement(project_id, file_id, installed.get(&fingerprint), &files)?
            }
        };
        mods::replace(self.client, &game_dir, kind, &old, &remote).await?;
        self.follow_renames(instance_id, kind, world, &[(old, remote)])
            .await
    }

    /// Everything the project page shows, without leaving the launcher.
    pub async fn project_page(
        &self,
        kind: ContentKind,
        project: &ProjectRef,
    ) -> Result<ProjectPage> {
        match project.source {
            Source::Modrinth => {
                let details = modrinth::project(self.client, &project.id).await?;
                Ok(ProjectPage {
                    page_url: format!(
                        "https://modrinth.com/{}/{}",
                        modrinth_section(kind),
                        details.slug
                    ),
                    title: details.title,
                    description: details.description,
                    format: "markdown",
                    body: details.body,
                    icon_url: details.icon_url,
                    gallery: details.gallery.into_iter().map(|image| image.url).collect(),
                    downloads: details.downloads,
                })
            }
            Source::Curseforge => {
                let curseforge = self.curseforge_api()?;
                let id = curseforge_id(&project.id)?;
                let (info, body) =
                    tokio::try_join!(curseforge.mod_info(id), curseforge.description(id))?;
                Ok(ProjectPage {
                    title: info.name,
                    description: info.summary,
                    format: "html",
                    body,
                    icon_url: info.logo.map(|logo| logo.thumbnail_url),
                    gallery: info.screenshots.into_iter().map(|shot| shot.url).collect(),
                    page_url: info.links.website_url,
                    downloads: info.download_count,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn modrinth_swap_requires_both_versions_to_belong_to_the_requested_project() {
        let selected: modrinth::Version = serde_json::from_value(json!({
            "id": "next", "project_id": "pack", "name": "Pack", "version_number": "2",
            "version_type": "release", "files": [{"filename": "pack.zip", "primary": true,
                "hashes":{"sha1": "abc"}, "size": 1, "url": "https://example.com/pack.zip"}]
        }))
        .unwrap();
        let old = modrinth::Version {
            id: "old".into(),
            ..selected.clone()
        };
        let other = modrinth::Version {
            project_id: "other".into(),
            ..selected.clone()
        };
        let pick =
            |installed, candidate| modrinth_replacement("pack", "next", installed, candidate);
        assert!(pick(Some(&old), &selected).is_ok());
        assert!(pick(None, &selected).is_err());
        assert!(pick(Some(&other), &selected).is_err());
        assert!(pick(Some(&old), &other).is_err());
        assert!(pick(Some(&old), &old).is_err());
    }

    #[test]
    fn curseforge_swap_uses_the_matching_file_id_and_rejects_another_project() {
        let selected: curseforge::File = serde_json::from_value(json!({
            "id": 2, "modId": 10, "fileName": "pack.zip", "downloadUrl": "https://example.com/pack.zip",
            "fileLength": 1, "hashes": [{"algo": 1, "value": "abc"}]
        })).unwrap();
        let old = curseforge::KnownFile {
            mod_id: 10,
            file_id: 1,
        };
        let other = curseforge::KnownFile {
            mod_id: 20,
            file_id: 3,
        };
        let files = std::slice::from_ref(&selected);
        assert!(curseforge_replacement(10, 2, None, files).is_err());
        assert!(curseforge_replacement(10, 2, Some(&other), files).is_err());
        assert!(curseforge_replacement(20, 2, Some(&other), files).is_err());
        assert!(curseforge_replacement(10, 3, Some(&old), files).is_err());
        let first = curseforge::File {
            id: 3,
            file_name: "other.zip".into(),
            ..selected.clone()
        };
        let matched = curseforge_replacement(10, 2, Some(&old), &[first, selected]).unwrap();
        assert_eq!(matched.file_name, "pack.zip");
    }

    #[test]
    fn search_results_share_the_same_contract_across_sources() {
        let hit = modrinth::SearchHit {
            project_id: "abc".into(),
            slug: "demo".into(),
            title: "Demo".into(),
            description: "Test".into(),
            author: "Author".into(),
            icon_url: None,
            downloads: 123,
            display_categories: vec![],
        };
        let project = curseforge::Mod {
            id: 42,
            name: "Demo".into(),
            slug: "demo".into(),
            summary: "Test".into(),
            download_count: 123,
            logo: None,
            authors: vec![curseforge::Author {
                name: "Author".into(),
            }],
            links: curseforge::Links {
                website_url: "https://example.com/demo".into(),
            },
            screenshots: vec![],
            class_id: None,
        };
        let first = CatalogPage::modrinth(
            modrinth::SearchResults {
                hits: vec![hit],
                total_hits: 41,
            },
            "modpack",
            PAGE_SIZE,
        );
        let last = CatalogPage::curseforge(
            curseforge::SearchResults {
                mods: vec![project],
                total: 40,
            },
            PAGE_SIZE,
        );
        for (page, source, id, url, more) in [
            (
                first,
                "modrinth",
                "abc",
                "https://modrinth.com/modpack/demo",
                true,
            ),
            (last, "curseforge", "42", "https://example.com/demo", false),
        ] {
            assert_eq!(
                serde_json::to_value(page).unwrap(),
                json!({
                    "hits": [{"source":source, "id":id, "pageUrl":url, "title":"Demo",
                    "description":"Test", "author":"Author", "iconUrl":null, "downloads":123}],
                    "hasMore":more
                })
            );
        }
    }

    #[test]
    fn an_out_of_range_page_cannot_wrap_to_the_first_page() {
        assert_eq!(offset(0).unwrap(), 0);
        assert!(offset(u32::MAX).is_err());
    }
}
