import { api, type World, type WorldBackup } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { relativeTime } from "#lib/format.ts";
import { locale, t } from "#lib/i18n/index.svelte.ts";

export function worldTitle({ name, folder }: World): string {
  return name === folder ? name : `${name} · ${folder}`;
}

export function worldDetails(world: World): string {
  const parts = [];
  if (world.gameMode) parts.push(t(`worlds.modes.${world.gameMode}`));
  if (world.lastPlayed) parts.push(relativeTime(world.lastPlayed));
  return parts.join(" · ");
}

export class WorldListState {
  worlds = $state.raw<World[] | null>(null);
  loadError = $state("");
  error = $state("");
  notice = $state("");
  working = $state(false);
  deleting = $state.raw<World | null>(null);
  confirming = $state(false);
  renaming = $state.raw<World | null>(null);
  renameOpen = $state(false);
  newName = $state("");
  renameError = $state("");

  backupsOpen = $state(false);
  backups = $state.raw<WorldBackup[] | null>(null);
  backupError = $state("");
  file = $state("");
  restoreError = $state("");
  deletingBackup = $state.raw<WorldBackup>();
  deleteBackupOpen = $state(false);
  private revision = 0;
  private backupRevision = 0;
  private active = true;

  constructor(
    private readonly instanceId: string,
    readonly busy: boolean,
  ) {}

  connect() {
    this.active = true;
    void this.load();
    return () => {
      this.active = false;
      this.revision++;
      this.backupRevision++;
    };
  }

  async load() {
    const revision = ++this.revision;
    this.worlds = null;
    this.loadError = "";
    this.confirming = false;
    this.renameOpen = false;
    try {
      const worlds = await api.worlds(this.instanceId);
      if (revision === this.revision) this.worlds = worlds;
    } catch (error) {
      if (revision === this.revision) this.loadError = describeError(error);
    }
  }

  private canChange(world: World) {
    return this.active && !this.busy && !this.working && this.worlds?.includes(world);
  }

  async openFolder(world: World) {
    if (!this.active || !this.worlds?.includes(world)) return;
    this.error = "";
    try {
      await api.openWorldFolder(this.instanceId, world.folder);
    } catch (error) {
      this.error = describeError(error);
    }
  }

  async backUp(world: World) {
    if (!this.canChange(world)) return;
    this.working = true;
    this.error = "";
    this.notice = t("worlds.backingUp");
    try {
      await api.backUpWorld(this.instanceId, world.folder);
      this.notice = t("worlds.saved");
    } catch (error) {
      this.notice = "";
      this.error = describeError(error);
    } finally {
      this.working = false;
    }
  }

  askDelete(world: World) {
    if (!this.canChange(world)) return;
    this.deleting = world;
    this.confirming = true;
  }

  async remove(world: World) {
    if (!this.confirming || this.deleting !== world || !this.canChange(world)) return;
    this.working = true;
    this.notice = "";
    this.error = "";
    try {
      await api.deleteWorld(this.instanceId, world.folder);
      if (this.active) await this.load();
    } finally {
      this.working = false;
    }
  }

  askRename(world: World) {
    if (!this.canChange(world)) return;
    this.renaming = world;
    this.newName = world.name;
    this.renameError = "";
    this.renameOpen = true;
  }

  async rename() {
    const world = this.renaming;
    const name = this.newName.trim();
    if (!world || !this.renameOpen || !name || !this.canChange(world)) return;
    this.working = true;
    this.renameError = "";
    this.notice = "";
    this.error = "";
    try {
      await api.renameWorld(this.instanceId, world.folder, name);
      if (this.active) await this.load();
    } catch (error) {
      this.renameError = describeError(error);
    } finally {
      this.working = false;
    }
  }

  async showBackups() {
    if (!this.active || this.busy || this.working) return;
    const revision = ++this.backupRevision;
    this.deletingBackup = undefined;
    this.deleteBackupOpen = false;
    this.backupsOpen = true;
    this.backups = null;
    this.backupError = "";
    this.restoreError = "";
    this.file = "";
    this.error = "";
    this.notice = "";
    try {
      const backups = await api.worldBackups(this.instanceId);
      if (revision !== this.backupRevision) return;
      this.backups = backups;
      this.file = backups[0]?.file ?? "";
    } catch (error) {
      if (revision === this.backupRevision) this.backupError = describeError(error);
    }
  }

  askDeleteBackup(backup: WorldBackup) {
    if (
      !this.active ||
      this.busy ||
      this.working ||
      !this.backupsOpen ||
      !this.backups?.includes(backup)
    )
      return;
    this.deletingBackup = backup;
    this.deleteBackupOpen = true;
  }

  async removeBackup() {
    const backup = this.deletingBackup;
    if (
      !this.active ||
      this.busy ||
      this.working ||
      !this.backupsOpen ||
      !this.deleteBackupOpen ||
      !backup ||
      !this.backups?.includes(backup)
    )
      return;
    this.working = true;
    this.restoreError = "";
    try {
      await api.deleteWorldBackup(this.instanceId, backup);
      if (!this.active) return;
      const index = this.backups.indexOf(backup);
      this.backups = this.backups.filter((current) => current !== backup);
      if (this.file === backup.file)
        this.file = this.backups[Math.min(index, this.backups.length - 1)]?.file ?? "";
      this.deleteBackupOpen = false;
    } catch (error) {
      this.restoreError = describeError(error);
    } finally {
      this.working = false;
    }
  }

  async restore() {
    if (
      !this.active ||
      this.busy ||
      this.working ||
      !this.backupsOpen ||
      this.deleteBackupOpen ||
      !this.backups?.some((backup) => backup.file === this.file)
    ) {
      return;
    }
    this.working = true;
    this.restoreError = "";
    this.notice = t("worlds.restoring");
    try {
      const folder = await api.restoreWorld(this.instanceId, this.file);
      if (!this.active) return;
      this.backupsOpen = false;
      this.notice = t("worlds.restored", { folder });
      await this.load();
    } catch (error) {
      this.notice = "";
      if (this.backupsOpen) this.restoreError = describeError(error);
      else this.error = describeError(error);
    } finally {
      this.working = false;
    }
  }
}

export function backupFormatter() {
  const language = locale();
  const date = new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short" });
  const units = ["byte", "kilobyte", "megabyte", "gigabyte"].map(
    (unit) => new Intl.NumberFormat(language, { style: "unit", unit, maximumFractionDigits: 1 }),
  );
  return ({ modified, size }: WorldBackup) => {
    const index = size < 1000 ? 0 : size < 1_000_000 ? 1 : size < 1_000_000_000 ? 2 : 3;
    const amount = units[index].format(size / 1000 ** index);
    return modified ? `${date.format(Date.parse(modified))} · ${amount}` : amount;
  };
}
