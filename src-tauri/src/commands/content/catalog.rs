use crate::error::CommandResult;
use crate::state::Launcher;
use selene_core::content::{
    CatalogPage, CategoryTag, ProjectPage, ProjectRef, ProjectVersion, Search, Source,
};
use selene_core::mods::{CatalogSort, ContentKind};
use tauri::State;

#[tauri::command]
pub fn has_curseforge(launcher: State<'_, Launcher>) -> bool {
    launcher.content().curseforge.is_some()
}

#[tauri::command]
#[allow(clippy::too_many_arguments, reason = "one argument per search filter")]
pub async fn search_catalog(
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    source: Source,
    query: String,
    categories: Vec<String>,
    sort: CatalogSort,
    page: u32,
) -> CommandResult<CatalogPage> {
    let search = Search {
        source,
        text: &query,
        categories: &categories,
        sort,
        page,
    };
    Ok(launcher
        .content()
        .search_catalog(&instance_id, kind, search)
        .await?)
}

#[tauri::command]
pub async fn catalog_categories(
    launcher: State<'_, Launcher>,
    kind: ContentKind,
    source: Source,
) -> CommandResult<Vec<CategoryTag>> {
    Ok(launcher.content().catalog_categories(kind, source).await?)
}

#[tauri::command]
pub async fn project_versions(
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    project: ProjectRef,
) -> CommandResult<Vec<ProjectVersion>> {
    Ok(launcher
        .content()
        .project_versions(&instance_id, kind, &project)
        .await?)
}

#[tauri::command]
pub async fn curseforge_changelog(
    launcher: State<'_, Launcher>,
    project_id: String,
    file_id: String,
) -> CommandResult<String> {
    Ok(launcher
        .content()
        .curseforge_changelog(&project_id, &file_id)
        .await?)
}

#[tauri::command]
pub async fn install_version(
    launcher: State<'_, Launcher>,
    instance_id: String,
    kind: ContentKind,
    world: Option<String>,
    project: ProjectRef,
    version_id: String,
    file_name: String,
) -> CommandResult<()> {
    let _edit = launcher.begin_edit(&instance_id).await?;
    Ok(launcher
        .content()
        .install_version(
            &instance_id,
            kind,
            world.as_deref(),
            &project,
            &version_id,
            &file_name,
        )
        .await?)
}

#[tauri::command]
pub async fn project_page(
    launcher: State<'_, Launcher>,
    kind: ContentKind,
    project: ProjectRef,
) -> CommandResult<ProjectPage> {
    Ok(launcher.content().project_page(kind, &project).await?)
}
