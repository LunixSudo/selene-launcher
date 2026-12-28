import { Channel, invoke } from "@tauri-apps/api/core";
import { ru } from "#lib/i18n/ru.ts";

export type VersionKind = "release" | "snapshot" | "old_beta" | "old_alpha";

export interface VersionSummary {
  id: string;
  kind: VersionKind;
  releaseTime: string;
  availableLoaders?: Loader[];
}

export type Loader =
  | "fabric"
  | "quilt"
  | "forge"
  | "neoforge"
  | "legacyfabric"
  | "ornithe"
  | "ornithequilt"
  | "liteloader"
  | "rift"
  | "modloader";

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

export type InstanceRef = Pick<Instance, "id" | "createdAt">;

export interface ExternalInstance {
  id: string;
  launcher: string;
  name: string;
  version: string;
  loader: LoaderVersion | null;
  shared: boolean;
  imported: boolean;
}

export interface CopyProgress {
  bytesCopied: number;
  totalBytes: number;
  verifying: boolean;
}

export interface InstanceInventory {
  worlds: number;
  mods: number;
  bytes: number;
  removable: boolean;
}

export interface InstanceMeasurement {
  id: string;
  inventory: InstanceInventory | null;
}

/** The catalog modpack used to create this instance. */
export interface PackOrigin {
  source: Source;
  projectId: string;
  versionId: string;
  versionName: string;
  /** Set during a pack version install. Keep it set if the install was interrupted. */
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
  revision: string;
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
  size: number;
  path: string;
  name: string;
  takenAt: string | null;
}

export interface LauncherUpdate {
  version: string;
  notes: string;
  portable: boolean;
}

export interface DiscordPresence {
  details: string;
  state: string | null;
  /** Discord counts elapsed time from this Unix timestamp in seconds. */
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
  project?: CatalogItem;
  folder?: string;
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
  project: CatalogItem;
  kind: ContentKind;
  sha1: string;
  title: string;
  requested: boolean;
}

export interface InstallPreview {
  prefetch?: number;
  ticket: number | null;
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
  | { kind: "conflictsWith" | "duplicate" | "disabledDependency"; title: string };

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

export type AddonFileRef = Pick<InstalledFile, "fileName" | "sha1">;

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

export interface ReportDraft {
  version: string;
  system: string;
  game: string;
  description: string;
  log: string | null;
}

export type ErrorKind = keyof typeof ru.errors;

export interface CommandError {
  kind: ErrorKind;
  message: string;
  serverCode?: string;
  instanceId?: string;
  transfer?: { received: number; total: number };
}

export interface LaunchProgress {
  instanceId: string;
  stage: "mods" | "files" | "java" | "loader";
  percent: number;
  transfer?: {
    filesDone: number;
    filesTotal: number;
    bytesDone: number;
    bytesTotal: number;
  };
}

export type ContentStage = "importing" | "installing" | "updating";

export interface ContentProgress {
  instanceId: string;
  /** `null` after the task finishes. */
  stage: ContentStage | null;
  filesDone: number;
  filesTotal: number;
  percent: number;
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
  /** Mods named in the crash log. */
  mods: string[];
  /** Enabled mods for a different version of Minecraft. */
  unfit: string[];
}

export interface GameExited {
  instanceId: string;
  code: number | null;
  crash: CrashReport | null;
}

export interface GameLog {
  instanceId: string;
  end: number;
}

export interface LogSnapshot {
  first: number;
  end: number;
  lines: string[];
}

function isTransfer(value: unknown): value is NonNullable<CommandError["transfer"]> {
  if (!value || typeof value !== "object" || !("received" in value) || !("total" in value))
    return false;
  const { received, total } = value;
  return (
    typeof received === "number" &&
    typeof total === "number" &&
    Number.isSafeInteger(received) &&
    Number.isSafeInteger(total) &&
    received > 0 &&
    received < total
  );
}

export function isCommandError(value: unknown): value is CommandError {
  return (
    typeof value === "object" &&
    value !== null &&
    "kind" in value &&
    typeof value.kind === "string" &&
    Object.hasOwn(ru.errors, value.kind) &&
    "message" in value &&
    typeof value.message === "string" &&
    (!("transfer" in value) || isTransfer(value.transfer)) &&
    (!("serverCode" in value) || typeof value.serverCode === "string") &&
    (!("instanceId" in value) || typeof value.instanceId === "string")
  );
}

export const api = {
  accounts: () => invoke<AccountList>("accounts"),
  signIn: () => invoke<Account>("sign_in"),
  cancelSignIn: () => invoke<void>("cancel_sign_in"),
  playerNameStatus: (name: string) => invoke<NameStatus>("player_name_status", { name }),
  createPlayer: (name: string) => invoke<Account>("create_player", { name }),
  nameChange: () => invoke<NameChange>("name_change"),
  changeName: (accountId: string, name: string) =>
    invoke<Account>("change_name", { accountId, name }),
  signOut: (id: string) => invoke<void>("sign_out", { id }),
  setActiveAccount: (id: string) => invoke<void>("set_active_account", { id }),
  versions: () => invoke<VersionSummary[]>("versions"),
  instances: () => invoke<Instance[]>("instances"),
  discoverInstances: (onMeasure: (measurement: InstanceMeasurement) => void) =>
    invoke<{ instances: ExternalInstance[]; skipped: number }>("discover_instances", {
      onMeasure: new Channel<InstanceMeasurement>(onMeasure),
    }),
  stopInstanceScan: () => invoke<void>("stop_instance_scan"),
  importExternalInstance: (id: string, onProgress: (progress: CopyProgress) => void) =>
    invoke<Instance>("import_external_instance", {
      id,
      onProgress: new Channel<CopyProgress>(onProgress),
    }),
  recycleExternalInstance: (
    sourceId: string,
    { id, createdAt }: InstanceRef,
    onProgress: (progress: CopyProgress) => void,
  ) =>
    invoke<void>("recycle_external_instance", {
      sourceId,
      id,
      createdAt,
      onProgress: new Channel<CopyProgress>(onProgress),
    }),
  loaderVersions: (loader: Loader, gameVersion: string, refresh = false) =>
    invoke<LoaderRelease[]>("loader_versions", { loader, gameVersion, refresh }),
  createInstance: (name: string, version: string, loader: LoaderVersion | null) =>
    invoke<Instance>("create_instance", { name, version, loader }),
  updateInstance: (
    { id, createdAt }: InstanceRef,
    name: string,
    icon: string | null,
    cover: string | null,
    group: string | null,
  ) => invoke<Instance>("update_instance", { id, createdAt, name, icon, cover, group }),
  duplicateInstance: ({ id, createdAt }: InstanceRef, name: string) =>
    invoke<Instance>("duplicate_instance", { id, createdAt, name }),
  openDataFolder: () => invoke<void>("open_data_folder"),
  openLogsFolder: () => invoke<void>("open_logs_folder"),
  logUiError: (message: string) => invoke<void>("log_ui_error", { message }),
  previewReport: (description: string, game: string, withLog: boolean) =>
    invoke<ReportDraft>("preview_report", { description, game, withLog }),
  reportProblem: (draft: ReportDraft) => invoke<void>("report_problem", { draft }),
  setLaunchOptions: (
    { id, createdAt }: InstanceRef,
    autoJavaArgs: boolean,
    javaArgs: string,
    javaPath: string | null,
  ) =>
    invoke<Instance>("set_launch_options", {
      instanceId: id,
      createdAt,
      autoJavaArgs,
      javaArgs,
      javaPath,
    }),
  config: () => invoke<LauncherConfig>("config"),
  privacyStatus: () =>
    invoke<{ version: string; accepted: boolean; updated: boolean }>("privacy_status"),
  acceptPrivacy: () => invoke<void>("accept_privacy"),
  createShortcut: ({ id, createdAt }: InstanceRef, icon: number[][]) =>
    invoke<void>("create_shortcut", { id, createdAt, icon }),
  updateShortcut: ({ id, createdAt }: InstanceRef, icon: number[][]) =>
    invoke<void>("update_shortcut", { id, createdAt, icon }),
  takeStartupLaunch: () => invoke<string | null>("take_startup_launch"),
  runningGames: () => invoke<{ id: string; stopping: boolean }[]>("running_games"),
  takeMissedCrashes: () => invoke<Record<string, CrashReport>>("take_missed_crashes"),
  checkUpdate: () => invoke<LauncherUpdate | null>("check_update"),
  installUpdate: (version: string) => invoke<LauncherUpdate | null>("install_update", { version }),
  setConfig: (config: LauncherConfig) => invoke<void>("set_config", { config }),
  exportSettings: (path: string, ui: unknown) =>
    invoke<void>("export_settings", { path, interface: ui }),
  importSettings: (path: string) =>
    invoke<{ interface: unknown; launcher: LauncherConfig }>("import_settings", { path }),
  skinProfile: (accountId: string) => invoke<SkinProfile>("skin_profile", { accountId }),
  applySkin: (accountId: string, id: string) =>
    invoke<SkinProfile>("apply_skin", { accountId, id }),
  resetSkin: (accountId: string) => invoke<SkinProfile>("reset_skin", { accountId }),
  setCape: (accountId: string, id: string | null) =>
    invoke<SkinProfile>("set_cape", { accountId, id }),
  savedSkins: () => invoke<SavedSkin[]>("saved_skins"),
  skinImage: (id: string) => invoke<string>("skin_image", { id }),
  saveCurrentSkin: (accountId: string, url: string) =>
    invoke<SavedSkin>("save_current_skin", { accountId, url }),
  addSkin: (path: string, variant: SkinVariant) => invoke<SavedSkin>("add_skin", { path, variant }),
  setSkinVariant: (id: string, variant: SkinVariant) =>
    invoke<void>("set_skin_variant", { id, variant }),
  removeSkin: (id: string, keepFile: boolean) => invoke<void>("remove_skin", { id, keepFile }),
  setDiscordPresence: (presence: DiscordPresence | null) =>
    invoke<void>("set_discord_presence", { presence }),
  gameLog: (instanceId: string, since: number) =>
    invoke<LogSnapshot>("game_log", { instanceId, since }),
  openInstanceFolder: (id: string) => invoke<void>("open_instance_folder", { id }),
  deleteInstance: (id: string, createdAt: string) =>
    invoke<void>("delete_instance", { id, createdAt }),
  memoryInfo: (instanceId: string) => invoke<MemoryInfo>("memory_info", { instanceId }),
  setInstanceMemory: ({ id, createdAt }: InstanceRef, maxMemoryMb: number | null) =>
    invoke<Instance>("set_instance_memory", { instanceId: id, createdAt, maxMemoryMb }),
  canUninstall: () => invoke<boolean>("can_uninstall"),
  uninstallLauncher: () => invoke<void>("uninstall_launcher"),
  prepareInstance: (id: string) => invoke<void>("prepare_instance", { id }),
  prefetchJava: () => invoke<void>("prefetch_java"),
  launchInstance: (
    id: string,
    server: string | null = null,
    world: string | null = null,
    legacyFixerFor?: string,
  ) =>
    invoke<void>("launch_instance", {
      id,
      server,
      world,
      ...(legacyFixerFor ? { legacyFixerFor } : {}),
    }),
  stopInstance: (id: string) => invoke<boolean>("stop_instance", { id }),
  cancelLaunch: (id: string) => invoke<void>("cancel_launch", { id }),
  worlds: (instanceId: string) => invoke<World[]>("worlds", { instanceId }),
  worldBackups: (instanceId: string) => invoke<WorldBackup[]>("world_backups", { instanceId }),
  deleteWorldBackup: (instanceId: string, backup: WorldBackup) =>
    invoke<void>("delete_world_backup", { instanceId, backup }),
  restoreWorld: (instanceId: string, backup: WorldBackup) =>
    invoke<string>("restore_world", { instanceId, backup }),
  renameWorld: (instanceId: string, world: World, name: string) =>
    invoke<string>("rename_world", { instanceId, world, name }),
  openWorldFolder: (instanceId: string, folder: string) =>
    invoke<void>("open_world_folder", { instanceId, folder }),
  backUpWorld: (instanceId: string, world: World) =>
    invoke<string>("back_up_world", { instanceId, world }),
  deleteWorld: (instanceId: string, world: World) =>
    invoke<void>("delete_world", { instanceId, world }),
  servers: (instanceId: string) => invoke<Server[]>("servers", { instanceId }),
  saveServers: (instanceId: string, servers: Server[], expected: Server[]) =>
    invoke<void>("save_servers", { instanceId, servers, expected }),
  screenshots: (instanceId: string) => invoke<Screenshot[]>("screenshots", { instanceId }),
  openScreenshot: (instanceId: string, shot: Screenshot) =>
    invoke<void>("open_screenshot", { instanceId, shot }),
  deleteScreenshot: (instanceId: string, shot: Screenshot) =>
    invoke<void>("delete_screenshot", { instanceId, shot }),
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
  hasCurseForge: () => invoke<boolean>("has_curseforge"),
  catalogCategories: (kind: ContentKind, source: Source) =>
    invoke<CategoryTag[]>("catalog_categories", { kind, source }),
  installedProjects: (
    instanceId: string,
    kind: ContentKind,
    world: string | null,
    source: Source,
  ) =>
    invoke<Record<string, AddonFileRef>>("installed_projects", { instanceId, kind, world, source }),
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
    queued: boolean,
  ) => invoke<InstallPreview>("preview_install", { instanceId, kind, world, items, queued }),
  prefetchCatalog: (server: boolean, handle: number, skip: string[]) =>
    invoke<void>("prefetch_catalog", { server, handle, skip }),
  releaseCatalogPrefetch: (server: boolean, handle: number) =>
    invoke<void>("release_catalog_prefetch", { server, handle }),
  installPlannedContent: (
    instanceId: string,
    kind: ContentKind,
    world: string | null,
    items: CatalogItem[],
    ticket: number,
  ) => invoke<InstallResult | null>("install_content", { instanceId, kind, world, items, ticket }),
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
  removeContent: (
    instanceId: string,
    kind: ContentKind,
    world: string | null,
    file: AddonFileRef,
  ) => invoke<void>("remove_content", { instanceId, kind, world, file }),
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
  changeVersion: ({ id, createdAt }: InstanceRef, version: string, loader: LoaderVersion | null) =>
    invoke<Instance>("change_version", { instanceId: id, createdAt, version, loader }),
  changeLoaderBuild: ({ id, createdAt }: InstanceRef, version: string) =>
    invoke<Instance>("change_loader_build", { instanceId: id, createdAt, version }),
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
  updateModpack: ({ id, createdAt }: InstanceRef, versionId: string | null) =>
    invoke<ImportResult>("update_modpack", { instanceId: id, createdAt, versionId }),
  exportPack: ({ id, createdAt }: Instance, path: string, folders: string[], format: PackFormat) =>
    invoke<void>("export_pack", { instanceId: id, createdAt, path, folders, format }),
};
