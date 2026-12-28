import type { Instance } from "#lib/api.ts";
import { playTime } from "#lib/format.ts";
import { locale, t } from "#lib/i18n/index.svelte.ts";
import { LOADER_NAMES } from "#lib/loaders.ts";
import { library } from "./instances.svelte.ts";
import { type SortOrder, settings } from "./settings.svelte.ts";

const names = $derived(new Intl.Collator(locale(), { numeric: true }));
const vanilla = $derived(t("instances.vanilla").toLowerCase());

function time(date: string | null) {
  return date ? Date.parse(date) || 0 : 0;
}

function sortInstances(instances: Instance[], order: SortOrder) {
  if (order === "name") return instances.toSorted((a, b) => names.compare(a.name, b.name));
  if (order === "playTime") {
    return instances.toSorted((a, b) => b.playSeconds - a.playSeconds);
  }

  return instances
    .map((instance) => ({
      instance,
      played: order === "lastPlayed" ? time(instance.lastPlayed) : 0,
      created: time(instance.createdAt),
    }))
    .sort((a, b) => b.played - a.played || b.created - a.created)
    .map(({ instance }) => instance);
}

export function matchesInstance(instance: Instance, needle: string) {
  return (
    instance.name.toLowerCase().includes(needle) ||
    instance.version.toLowerCase().includes(needle) ||
    instance.group?.toLowerCase().includes(needle) ||
    (instance.loader
      ? instance.loader.loader.includes(needle) ||
        LOADER_NAMES[instance.loader.loader].toLowerCase().includes(needle) ||
        instance.loader.version.toLowerCase().includes(needle)
      : vanilla.includes(needle) || "vanilla".includes(needle))
  );
}

export class InstanceList {
  query = $state("");
  private needle = $derived(this.query.trim().toLowerCase());
  searching = $derived(this.needle !== "");
  private ungroupedCollapsed = $state(false);

  // The query changes more often than the library order.
  private ordered = $derived(sortInstances(library.instances, settings.sort));
  featured = $derived(
    settings.instanceView === "grid" &&
      settings.sort === "lastPlayed" &&
      !this.searching &&
      this.ordered[0] &&
      time(this.ordered[0].lastPlayed) > 0
      ? this.ordered[0].id
      : null,
  );

  groups = $derived.by(() => {
    const groups = new Map<string | null, Instance[]>();
    const needle = this.needle;
    for (const instance of this.ordered) {
      if (needle && !matchesInstance(instance, needle)) continue;
      const group = groups.get(instance.group);
      if (group) group.push(instance);
      else groups.set(instance.group, [instance]);
    }
    return [...groups].sort(([a], [b]) => (a === null ? -1 : b === null ? 1 : names.compare(a, b)));
  });

  played = $derived.by(() => {
    let total = 0;
    let most: Instance | undefined;
    for (const instance of library.instances) {
      total += instance.playSeconds;
      if (!most || instance.playSeconds > most.playSeconds) most = instance;
    }
    return most && total >= 60 ? { time: playTime(total), name: most.name } : null;
  });

  collapsed(name: string | null) {
    if (this.searching) return false;
    return name === null ? this.ungroupedCollapsed : settings.collapsedGroups.includes(name);
  }

  toggleGroup(name: string | null) {
    if (name === null) {
      this.ungroupedCollapsed = !this.ungroupedCollapsed;
      return;
    }
    settings.collapsedGroups = settings.collapsedGroups.includes(name)
      ? settings.collapsedGroups.filter((group) => group !== name)
      : [...settings.collapsedGroups, name];
  }
}
