type NamedItem = { id: string; name: string };

export function availableName(input: string, items: readonly NamedItem[], currentId?: string) {
  const name = input.trim();
  if (!name) return "";
  const taken = new Set(
    items.filter((item) => item.id !== currentId).map((item) => item.name.trim().toLowerCase()),
  );
  if (!taken.has(name.toLowerCase())) return name;

  const match = /^(.*) \((\d+)\)$/.exec(name);
  const base =
    match?.[1] && Number(match[2]) >= 2 && taken.has(match[1].toLowerCase()) ? match[1] : name;
  const chars = Array.from(base);
  for (let index = 2; ; index++) {
    const suffix = ` (${index})`;
    const candidate =
      chars
        .slice(0, 64 - suffix.length)
        .join("")
        .trimEnd() + suffix;
    if (!taken.has(candidate.toLowerCase())) return candidate;
  }
}
