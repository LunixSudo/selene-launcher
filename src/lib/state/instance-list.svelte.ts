import type { Instance } from "#lib/api.ts";
import { playTime } from "#lib/format.ts";
import { library } from "./instances.svelte.ts";
import { type SortOrder, settings } from "./settings.svelte.ts";

function compare(order: SortOrder): (a: Instance, b: Instance) => number {
  const time = (date: string | null) => (date ? Date.parse(date) : 0);
  switch (order) {
    case "name":
      return (a, b) => a.name.localeCompare(b.name);
    case "playTime":
      return (a, b) => b.playSeconds - a.playSeconds;
    case "created":
      return (a, b) => time(b.createdAt) - time(a.createdAt);
    case "lastPlayed":
      return (a, b) =>
        time(b.lastPlayed) - time(a.lastPlayed) || time(b.createdAt) - time(a.createdAt);
  }
}

function matches(instance: Instance, needle: string) {
  return (
    instance.name.toLowerCase().includes(needle) ||
    instance.version.includes(needle) ||
    instance.loader?.loader.includes(needle) ||
    instance.group?.toLowerCase().includes(needle)
  );
}

export class InstanceList {
  query = $state("");
  private needle = $derived(this.query.trim().toLowerCase());
  searching = $derived(this.needle !== "");
  private ungroupedCollapsed = $state(false);

  // The search changes much more often than the order of the library.
  private ordered = $derived([...library.instances].sort(compare(settings.sort)));
  featured = $derived(
    settings.instanceView === "grid" &&
      settings.sort === "lastPlayed" &&
      !this.searching &&
      this.ordered[0]?.lastPlayed
      ? this.ordered[0].id
      : null,
  );

  groups = $derived.by(() => {
    const groups = new Map<string | null, Instance[]>();
    const needle = this.needle;
    for (const instance of this.ordered) {
      if (needle && !matches(instance, needle)) continue;
      const group = groups.get(instance.group);
      if (group) group.push(instance);
      else groups.set(instance.group, [instance]);
    }
    return [...groups].sort(([a], [b]) => (a === null ? -1 : b === null ? 1 : a.localeCompare(b)));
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
