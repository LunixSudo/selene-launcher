import { Channel, invoke } from "@tauri-apps/api/core";

export type VersionKind = "release" | "snapshot" | "old_beta" | "old_alpha";

export interface VersionSummary {
  id: string;
  kind: VersionKind;
  releaseTime: string;
}

export type Loader = "fabric" | "quilt" | "forge" | "neoforge";

export type OptifineState = "available" | "installed" | "unavailable";

export interface LoaderVersion {
  loader: Loader;
  version: string;
}

export interface LoaderRelease {
  version: string;
  stable: boolean;
  recommended: boolean;
}

export interface Instance {
  id: string;
  name: string;
  version: string;
  loader: LoaderVersion | null;
  createdAt: string;
  lastPlayed: string | null;
  maxMemoryMb: number | null;
  icon: string | null;
  cover: string | null;
  playSeconds: number;
  gameLaunches?: Record<string, Record<string, number>>;
  autoJavaArgs: boolean;
  javaArgs: string;
  javaPath: string | null;
  group: string | null;
  pack: PackOrigin | null;
}

/** The catalog modpack an instance was made from. */
export interface PackOrigin {
  source: Source;
  projectId: string;
  versionId: string;
  versionName: string;
  /** Set while a version of the pack is being put in; left set if that was cut short. */
  installing?: string;
}

export interface PackVersion {
  id: string;
  name: string;
  gameVersions: string[];
  loaders: string[];
  published: string | null;
  release: boolean;
}

export type GameMode = "survival" | "creative" | "adventure" | "spectator" | "hardcore";

export interface WorldBackup {
  file: string;
  size: number;
  modified: string | null;
}

export interface World {
  folder: string;
  name: string;
  lastPlayed: string | null;
  gameMode: GameMode | null;
  icon: string | null;
}

export interface Server {
  name: string;
  address: string;
  icon: string | null;
}

export interface Screenshot {
  path: string;
  name: string;
  takenAt: string | null;
}

export interface LauncherUpdate {
  version: string;
  notes: string;
  url: string;
}

export interface DiscordPresence {
  details: string;
  state: string | null;
  /** Unix seconds; Discord counts the elapsed time from it. */
  startedAt: number | null;
}

export interface LauncherConfig {
  autoUpdateMods: boolean;
  autoUpdateJava: boolean;
  highPerformanceGpu: boolean;
  maxDownloads: number | null;
  speedLimitKib: number | null;
  gameLanguage: string | null;
  gameWindow: GameWindow;
}

export type GameWindow =
  { mode: "fullscreen" } | { mode: "standard" } | { mode: "custom"; width: number; height: number };

export interface Account {
  id: string;
  name: string;
  skin: string | null;
}

export type SkinVariant = "classic" | "slim";

export interface SkinProfile {
  id: string;
  name: string;
  skin: { url: string; variant: SkinVariant } | null;
  capes: Cape[];
}

export interface Cape {
  id: string;
  name: string;
  url: string;
  active: boolean;
}

export interface SavedSkin {
  id: string;
  name: string;
  variant: SkinVariant;
  /** Data URL of the PNG. */
  image: string;
}

export interface AccountList {
  accounts: Account[];
  active: string | null;
}

export type Source = "modrinth" | "curseforge";
export type PackFormat = "mrpack" | "curseforge";

export interface CatalogHit {
  source: Source;
  id: string;
  title: string;
  description: string;
  author: string;
  iconUrl: string | null;
  downloads: number;
  pageUrl: string;
}

export interface CatalogPage {
  hits: CatalogHit[];
  hasMore: boolean;
}

export interface ManualDownload {
  title: string;
  url: string;
}

export interface ImportResult {
  instance: Instance;
  manual: ManualDownload[];
  modsLeftBehind: boolean;
}

export interface CatalogItem {
  source: Source;
  id: string;
}

export interface PlannedFile {
  title: string;
  requested: boolean;
}

export interface InstallPreview {
  mods: PlannedFile[];
  manual: ManualDownload[];
}

export interface InstallResult {
  installed: number;
  manual: ManualDownload[];
}

export type ContentKind = "mod" | "resourcePack" | "shaderPack" | "dataPack";
export type CatalogSort = "relevance" | "downloads" | "newest" | "updated";

export interface CategoryTag {
  id: string;
  name: string;
}

export interface ProjectRef {
  source: Source;
  id: string;
}

export type Issue =
  | { kind: "requires"; title: string; project: ProjectRef }
  | { kind: "conflictsWith" | "duplicate"; title: string };

export interface InstalledFile {
  fileName: string;
  enabled: boolean;
  sha1: string;
  size: number;
  title: string | null;
  iconUrl: string | null;
  versionNumber: string | null;
  project: ProjectRef | null;
  issues: Issue[];
  fitsVersion: boolean | null;
}

export interface ContentUpdate {
  fileName: string;
  title: string;
  from: string | null;
  to: string;
}

export interface VersionChange {
  updated: ContentUpdate[];
  incompatible: string[];
  unknown: string[];
}

export interface ProjectVersion {
  id: string;
  name: string;
  versionNumber: string;
  published: string | null;
  channel: "release" | "beta" | "alpha";
  changelog: string | null;
}

export interface ProjectPage {
  title: string;
  description: string;
  format: "markdown" | "html";
  body: string;
  iconUrl: string | null;
  gallery: string[];
  pageUrl: string;
  downloads: number;
}

export interface MemoryInfo {
  total: number;
  max: number;
  recommended: number;
}

export type NameStatus = "available" | "taken" | "notAllowed";

export interface NameChange {
  allowed: boolean;
  nextChange: string | null;
}

export type ErrorKind =
  | "notSignedIn"
  | "signInCancelled"
  | "needsPlayerName"
  | "nameTaken"
  | "nameNotAllowed"
  | "noXboxAccount"
  | "regionBlocked"
  | "childAccount"
  | "gameNotOwned"
  | "sessionExpired"
  | "authService"
  | "keyring"
  | "io"
  | "diskFull"
  | "unknownVersion"
  | "unknownInstance"
  | "invalidPack"
  | "unsupportedLoader"
  | "loaderInstaller"
  | "invalidSkin"
  | "invalidSettingsFile"
  | "noLoader"
  | "noWorld"
  | "invalidServerList"
  | "serverListChanged"
  | "invalidArchive"
  | "noCompatibleVersion"
  | "alreadyRunning"
  | "packIncomplete"
  | "gameRunning"
  | "cancelled"
  | "javaNotFound"
  | "invalidJavaArgs"
  | "spawn"
  | "network"
  | "core";

export interface CommandError {
  kind: ErrorKind;
  message: string;
  instanceId?: string;
}

export interface LaunchProgress {
  instanceId: string;
  stage: "mods" | "files" | "java" | "loader";
  bytesDone: number;
  bytesTotal: number;
}

export type ContentStage = "importing" | "installing" | "updating";

export interface ContentProgress {
  instanceId: string;
  /** `null` once the task has ended. */
  stage: ContentStage | null;
  filesDone: number;
  filesTotal: number;
  bytesDone: number;
  bytesTotal: number;
}

export type CrashCause =
  | "outOfMemory"
  | "systemMemory"
  | "wrongJava"
  | "missingDependency"
  | "wrongGameVersion"
  | "incompatibleMods"
  | "modError"
  | "graphicsDriver"
  | "unknown";

export interface CrashReport {
  cause: CrashCause;
  details: string[];
  /** The mods the log blames. */
  mods: string[];
  /** Enabled mods made for another game version. */
  unfit: string[];
}

export interface GameExited {
  instanceId: string;
  code: number | null;
  crash: CrashReport | null;
}

export interface LogLine {
  number: number;
  text: string;
}

export interface GameLog {
  instanceId: string;
  lines: LogLine[];
}

export interface LogSnapshot {
  lines: string[];
  /** The number the next line will get. */
  end: number;
}

export function isCommandError(value: unknown): value is CommandError {
  return typeof value === "object" && value !== null && "kind" in value && "message" in value;
}

export const api = {
  accounts: () => invoke<AccountList>("accounts"),
  signIn: () => invoke<Account>("sign_in"),
  cancelSignIn: () => invoke<void>("cancel_sign_in"),
  playerNameStatus: (name: string) => invoke<NameStatus>("player_name_status", { name }),
  createPlayer: (name: string) => invoke<Account>("create_player", { name }),
  nameChange: () => invoke<NameChange>("name_change"),
  changeName: (name: string) => invoke<Account>("change_name", { name }),
  signOut: (id: string) => invoke<void>("sign_out", { id }),
  setActiveAccount: (id: string) => invoke<void>("set_active_account", { id }),
  versions: () => invoke<VersionSummary[]>("versions"),
  instances: () => invoke<Instance[]>("instances"),
  loaderVersions: (loader: Loader, gameVersion: string) =>
    invoke<LoaderRelease[]>("loader_versions", { loader, gameVersion }),
  createInstance: (name: string, version: string, loader: LoaderVersion | null) =>
    invoke<Instance>("create_instance", { name, version, loader }),
  updateInstance: (
    id: string,
    name: string,
    icon: string | null,
    cover: string | null,
    group: string | null,
  ) => invoke<Instance>("update_instance", { id, name, icon, cover, group }),
  duplicateInstance: (id: string, name: string) =>
    invoke<Instance>("duplicate_instance", { id, name }),
  openDataFolder: () => invoke<void>("open_data_folder"),
  openLogsFolder: () => invoke<void>("open_logs_folder"),
  logUiError: (message: string) => invoke<void>("log_ui_error", { message }),
  reportProblem: (description: string, game: string, withLog: boolean) =>
    invoke<void>("report_problem", { description, game, withLog }),
  setLaunchOptions: (
    instanceId: string,
    autoJavaArgs: boolean,
    javaArgs: string,
    javaPath: string | null,
  ) => invoke<Instance>("set_launch_options", { instanceId, autoJavaArgs, javaArgs, javaPath }),
  config: () => invoke<LauncherConfig>("config"),
  privacyStatus: () =>
    invoke<{ version: string; accepted: boolean; updated: boolean }>("privacy_status"),
  acceptPrivacy: () => invoke<void>("accept_privacy"),
  createShortcut: (id: string, icon: number[][]) => invoke<void>("create_shortcut", { id, icon }),
  updateShortcut: (id: string, icon: number[][]) => invoke<void>("update_shortcut", { id, icon }),
  takeStartupLaunch: () => invoke<string | null>("take_startup_launch"),
  runningGames: () => invoke<{ id: string; stopping: boolean }[]>("running_games"),
  takeMissedCrashes: () => invoke<Record<string, CrashReport>>("take_missed_crashes"),
  checkUpdate: () => invoke<LauncherUpdate | null>("check_update"),
  installUpdate: () => invoke<void>("install_update"),
  setConfig: (config: LauncherConfig) => invoke<void>("set_config", { config }),
  exportSettings: (path: string, ui: unknown) =>
    invoke<void>("export_settings", { path, interface: ui }),
  importSettings: (path: string) =>
    invoke<{ interface: unknown; launcher: LauncherConfig }>("import_settings", { path }),
  skinProfile: () => invoke<SkinProfile>("skin_profile"),
  applySkin: (id: string) => invoke<SkinProfile>("apply_skin", { id }),
  resetSkin: () => invoke<SkinProfile>("reset_skin"),
  setCape: (id: string | null) => invoke<SkinProfile>("set_cape", { id }),
  savedSkins: () => invoke<SavedSkin[]>("saved_skins"),
  saveCurrentSkin: () => invoke<SavedSkin>("save_current_skin"),
  addSkin: (path: string, variant: SkinVariant) => invoke<SavedSkin>("add_skin", { path, variant }),
  setSkinVariant: (id: string, variant: SkinVariant) =>
    invoke<void>("set_skin_variant", { id, variant }),
  removeSkin: (id: string) => invoke<void>("remove_skin", { id }),
  setDiscordPresence: (presence: DiscordPresence | null) =>
    invoke<void>("set_discord_presence", { presence }),
  gameLog: (instanceId: string) => invoke<LogSnapshot>("game_log", { instanceId }),
  openInstanceFolder: (id: string) => invoke<void>("open_instance_folder", { id }),
  deleteInstance: (id: string) => invoke<void>("delete_instance", { id }),
  memoryInfo: (instanceId: string) => invoke<MemoryInfo>("memory_info", { instanceId }),
  setInstanceMemory: (instanceId: string, maxMemoryMb: number | null) =>
    invoke<Instance>("set_instance_memory", { instanceId, maxMemoryMb }),
  canUninstall: () => invoke<boolean>("can_uninstall"),
  uninstallLauncher: () => invoke<void>("uninstall_launcher"),
  prepareInstance: (id: string) => invoke<void>("prepare_instance", { id }),
  prefetchJava: () => invoke<void>("prefetch_java"),
  launchInstance: (id: string, server: string | null = null, world: string | null = null) =>
    invoke<void>("launch_instance", { id, server, world }),
  stopInstance: (id: string) => invoke<boolean>("stop_instance", { id }),
  cancelLaunch: (id: string) => invoke<void>("cancel_launch", { id }),
  worlds: (instanceId: string) => invoke<World[]>("worlds", { instanceId }),
  worldBackups: (instanceId: string) => invoke<WorldBackup[]>("world_backups", { instanceId }),
  deleteWorldBackup: (instanceId: string, backup: WorldBackup) =>
    invoke<void>("delete_world_backup", { instanceId, backup }),
  restoreWorld: (instanceId: string, file: string) =>
    invoke<string>("restore_world", { instanceId, file }),
  renameWorld: (instanceId: string, folder: string, name: string) =>
    invoke<void>("rename_world", { instanceId, folder, name }),
  openWorldFolder: (instanceId: string, folder: string) =>
    invoke<void>("open_world_folder", { instanceId, folder }),
  backUpWorld: (instanceId: string, folder: string) =>
    invoke<string>("back_up_world", { instanceId, folder }),
  deleteWorld: (instanceId: string, folder: string) =>
    invoke<void>("delete_world", { instanceId, folder }),
  servers: (instanceId: string) => invoke<Server[]>("servers", { instanceId }),
  saveServers: (instanceId: string, servers: Server[], expected: Server[]) =>
    invoke<void>("save_servers", { instanceId, servers, expected }),
  screenshots: (instanceId: string) => invoke<Screenshot[]>("screenshots", { instanceId }),
  openScreenshot: (instanceId: string, name: string) =>
    invoke<void>("open_screenshot", { instanceId, name }),
  deleteScreenshot: (instanceId: string, name: string) =>
    invoke<void>("delete_screenshot", { instanceId, name }),
  searchCatalog: (
    instanceId: string,
    kind: ContentKind,
    source: Source,
    query: string,
    categories: string[],
    sort: CatalogSort,
    page: number,
  ) =>
    invoke<CatalogPage>("search_catalog", {
      instanceId,
      kind,
      source,
      query,
      categories,
      sort,
      page,
    }),
  catalogCategories: (kind: ContentKind, source: Source) =>
    invoke<CategoryTag[]>("catalog_categories", { kind, source }),
  installedProjects: (
    instanceId: string,
    kind: ContentKind,
    world: string | null,
    source: Source,
  ) => invoke<Record<string, string>>("installed_projects", { instanceId, kind, world, source }),
  installedContent: (
    instanceId: string,
    kind: ContentKind,
    world: string | null,
    preview: (files: InstalledFile[]) => void,
  ) =>
    invoke<InstalledFile[]>("installed_content", {
      instanceId,
      kind,
      world,
      preview: new Channel<InstalledFile[]>(preview),
    }),
  refreshInstalledLabels: (hashes: string[]) =>
    invoke<Record<string, { title: string; iconUrl: string | null }>>("refresh_installed_labels", {
      hashes,
    }),
  previewInstall: (
    instanceId: string,
    kind: ContentKind,
    world: string | null,
    items: CatalogItem[],
  ) => invoke<InstallPreview>("preview_install", { instanceId, kind, world, items }),
  installContent: (
    instanceId: string,
    kind: ContentKind,
    world: string | null,
    items: CatalogItem[],
  ) => invoke<InstallResult>("install_content", { instanceId, kind, world, items }),
  setContentEnabled: (
    instanceId: string,
    kind: ContentKind,
    world: string | null,
    fileName: string,
    enabled: boolean,
  ) => invoke<void>("set_content_enabled", { instanceId, kind, world, fileName, enabled }),
  watchContent: (instanceId: string, kind: ContentKind, world: string | null) =>
    invoke<void>("watch_content", { instanceId, kind, world }),
  unwatchContent: () => invoke<void>("unwatch_content"),
  optifineState: (instanceId: string) => invoke<OptifineState>("optifine_state", { instanceId }),
  openOptifine: (instanceId: string) => invoke<void>("open_optifine", { instanceId }),
  removeContent: (instanceId: string, kind: ContentKind, world: string | null, fileName: string) =>
    invoke<void>("remove_content", { instanceId, kind, world, fileName }),
  countContentUpdates: (
    instanceId: string,
    kind: ContentKind,
    hashes: string[] | null,
    preview?: (files: InstalledFile[]) => void,
  ) =>
    invoke<number | null>("count_content_updates", {
      instanceId,
      kind,
      hashes,
      preview: preview ? new Channel<InstalledFile[]>(preview) : null,
    }),
  checkUpdates: (instanceId: string, kind: ContentKind, world: string | null) =>
    invoke<ContentUpdate[]>("check_updates", { instanceId, kind, world }),
  updateContent: (instanceId: string, kind: ContentKind, world: string | null) =>
    invoke<number>("update_content", { instanceId, kind, world }),
  projectVersions: (instanceId: string, kind: ContentKind, project: ProjectRef) =>
    invoke<ProjectVersion[]>("project_versions", { instanceId, kind, project }),
  curseforgeChangelog: (projectId: string, fileId: string) =>
    invoke<string>("curseforge_changelog", { projectId, fileId }),
  installVersion: (
    instanceId: string,
    kind: ContentKind,
    world: string | null,
    project: ProjectRef,
    versionId: string,
    fileName: string,
  ) => invoke<void>("install_version", { instanceId, kind, world, project, versionId, fileName }),
  previewVersionChange: (instanceId: string, version: string, loader: LoaderVersion | null) =>
    invoke<VersionChange>("preview_version_change", { instanceId, version, loader }),
  changeVersion: (instanceId: string, version: string, loader: LoaderVersion | null) =>
    invoke<Instance>("change_version", { instanceId, version, loader }),
  changeLoaderBuild: (instanceId: string, version: string) =>
    invoke<Instance>("change_loader_build", { instanceId, version }),
  projectPage: (kind: ContentKind, project: ProjectRef) =>
    invoke<ProjectPage>("project_page", { kind, project }),
  importPack: (path: string) => invoke<ImportResult>("import_pack", { path }),
  searchModpacks: (
    source: Source,
    query: string,
    gameVersion: string | null,
    sort: CatalogSort,
    page: number,
  ) => invoke<CatalogPage>("search_modpacks", { source, query, gameVersion, sort, page }),
  modpackVersions: (source: Source, projectId: string) =>
    invoke<PackVersion[]>("modpack_versions", { source, projectId }),
  installModpack: (source: Source, projectId: string, versionId: string | null, title: string) =>
    invoke<ImportResult>("install_modpack", { source, projectId, versionId, title }),
  updateModpack: (instanceId: string, versionId: string | null) =>
    invoke<ImportResult>("update_modpack", { instanceId, versionId }),
  exportPack: (instanceId: string, path: string, folders: string[], format: PackFormat) =>
    invoke<void>("export_pack", { instanceId, path, folders, format }),
};
