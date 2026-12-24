import { open } from "@tauri-apps/plugin-dialog";
import { api, type Instance, type InstanceRef, type MemoryInfo } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { locale, t } from "#lib/i18n/index.svelte.ts";
import { COLLECTORS, hasFlag, JAVA_FLAGS, type JavaFlag, toggleFlag } from "#lib/java-args.ts";
import { patchInstance } from "./instances.svelte.ts";

const flags = Object.keys(JAVA_FLAGS) as JavaFlag[];
const pending = new Map<string, LaunchPreferences>();

export function gigabytes(megabytes: number) {
  const count = new Intl.NumberFormat(locale(), { maximumFractionDigits: 1 }).format(
    megabytes / 1024,
  );
  return t("instance.gigabytes", { count });
}

function draftKey({ id, createdAt }: InstanceRef) {
  return JSON.stringify([id, createdAt]);
}

export function preferencesFor(instance: Instance) {
  return pending.get(draftKey(instance)) ?? new LaunchPreferences(instance);
}

export function matchingFlags(text: string) {
  const query = text.trim().toLowerCase();
  if (!query) return flags;
  return flags.filter((flag) =>
    [
      t(`launchOptions.flags.${flag}`),
      t(`launchOptions.flagHints.${flag}`),
      ...JAVA_FLAGS[flag],
    ].some((value) => value.toLowerCase().includes(query)),
  );
}

class LaunchPreferences {
  private readonly target: InstanceRef;
  private readonly key: string;
  private memoryRequest = 0;
  private savedMemory: number | null;
  private failedMemory: number | null | undefined;
  private reopenPicker = false;
  private saving = false;
  private again = false;

  manual = $state<number | null>(null);
  info = $state.raw<MemoryInfo>();
  memoryError = $state("");
  savingMemory = $state(false);
  javaPath = $state<string | null>(null);
  autoJavaArgs = $state(true);
  javaArgs = $state("");
  error = $state("");
  switchingTo = $state<JavaFlag | null>(null);
  confirmingSwitch = $state(false);

  constructor(instance: Instance) {
    this.target = { id: instance.id, createdAt: instance.createdAt };
    this.key = draftKey(instance);
    this.savedMemory = instance.maxMemoryMb;
    this.manual = this.savedMemory;
    this.javaArgs = instance.javaArgs;
    this.autoJavaArgs = instance.autoJavaArgs;
    this.javaPath = instance.javaPath;
  }

  loadMemory = async () => {
    const request = ++this.memoryRequest;
    if (this.failedMemory === undefined) this.memoryError = "";
    this.info = undefined;
    try {
      const info = await api.memoryInfo(this.target.id);
      if (request === this.memoryRequest) this.info = info;
    } catch (error) {
      if (request === this.memoryRequest) this.memoryError = describeError(error);
    }
  };

  async saveMemory(amount: number | null) {
    if (this.savingMemory) return;
    this.savingMemory = true;
    this.manual = amount;
    this.failedMemory = undefined;
    this.memoryError = "";
    pending.set(this.key, this);
    try {
      const { maxMemoryMb } = await api.setInstanceMemory(this.target, amount);
      this.savedMemory = maxMemoryMb;
      this.manual = maxMemoryMb;
      patchInstance(this.target, { maxMemoryMb });
    } catch (error) {
      this.manual = this.savedMemory;
      this.failedMemory = amount;
      this.memoryError = describeError(error);
    } finally {
      this.savingMemory = false;
      if (!this.saving) pending.delete(this.key);
    }
  }

  retryMemory = () =>
    this.failedMemory === undefined || !this.info
      ? this.loadMemory()
      : this.saveMemory(this.failedMemory);

  // A blur and a checkbox change can happen on the same click. Save the newest
  // combined values after the outstanding write instead of racing it.
  save = async () => {
    if (this.saving) {
      this.again = true;
      return;
    }
    this.saving = true;
    this.reopenPicker = false;
    pending.set(this.key, this);
    try {
      do {
        this.again = false;
        this.error = "";
        try {
          const saved = await api.setLaunchOptions(
            this.target,
            this.autoJavaArgs,
            this.javaArgs,
            this.javaPath,
          );
          patchInstance(this.target, {
            autoJavaArgs: saved.autoJavaArgs,
            javaArgs: saved.javaArgs,
            javaPath: saved.javaPath,
          });
        } catch (error) {
          this.error = describeError(error);
        }
      } while (this.again);
    } finally {
      this.saving = false;
      if (!this.savingMemory) pending.delete(this.key);
    }
  };

  setFlag(flag: JavaFlag, on: boolean, input: HTMLInputElement) {
    if (on && COLLECTORS.includes(flag) && (flag === "zgc" || hasFlag(this.javaArgs, "zgc"))) {
      input.checked = false;
      this.switchingTo = flag;
      this.confirmingSwitch = true;
      return;
    }
    this.javaArgs = toggleFlag(this.javaArgs, flag, on);
    void this.save();
  }

  switchCollector = async () => {
    if (!this.switchingTo) return;
    this.javaArgs = toggleFlag(this.javaArgs, this.switchingTo, true);
    await this.save();
  };

  setPath(path: string | null) {
    this.javaPath = path;
    return this.save();
  }

  chooseJava = async () => {
    this.error = "";
    try {
      const path = await open({
        title: t("launchOptions.chooseJava"),
        filters: navigator.userAgent.includes("Windows")
          ? [{ name: "Java", extensions: ["exe"] }]
          : undefined,
      });
      if (path) await this.setPath(path);
    } catch (error) {
      this.reopenPicker = true;
      this.error = describeError(error);
    }
  };

  retry = () => (this.reopenPicker ? this.chooseJava() : this.save());
}
