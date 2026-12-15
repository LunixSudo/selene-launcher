const commands = [
  "ban ",
  "difficulty easy",
  "difficulty hard",
  "difficulty normal",
  "difficulty peaceful",
  "gamemode adventure ",
  "gamemode creative ",
  "gamemode spectator ",
  "gamemode survival ",
  "gamerule ",
  "help",
  "kick ",
  "list",
  "op ",
  "pardon ",
  "save-all",
  "say ",
  "stop",
  "time set day",
  "time set night",
  "weather clear",
  "weather rain",
  "weather thunder",
  "whitelist add ",
  "whitelist list",
  "whitelist remove ",
];

export function commandSuggestions(input: string, logs: readonly string[]): string[] {
  const prefix = input.trimStart().replace(/^\//, "");
  if (!prefix) return [];
  const candidates = new Set(commands);
  const playerCommand = /^(?:(?:op|kick|ban|tp) |gamemode \w+ |whitelist (?:add|remove) )/i.exec(
    prefix,
  );
  if (playerCommand) {
    const players = new Set<string>();
    for (const line of logs) {
      const event = /:\s+([A-Za-z0-9_]{1,16}) (joined|left) the game/.exec(line);
      if (event?.[2] === "joined") players.add(event[1]);
      if (event?.[2] === "left") players.delete(event[1]);
    }
    for (const player of players) candidates.add(playerCommand[0] + player);
  }
  return [...candidates].filter(
    (item) => item.toLowerCase().startsWith(prefix.toLowerCase()) && item !== prefix,
  );
}
