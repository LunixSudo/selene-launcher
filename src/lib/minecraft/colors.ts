export const textColors = new Map([
  ["aqua", "#55ffff"],
  ["black", "#000000"],
  ["blue", "#5555ff"],
  ["dark_aqua", "#00aaaa"],
  ["dark_blue", "#0000aa"],
  ["dark_gray", "#555555"],
  ["dark_green", "#00aa00"],
  ["dark_purple", "#aa00aa"],
  ["dark_red", "#aa0000"],
  ["gold", "#ffaa00"],
  ["gray", "#aaaaaa"],
  ["green", "#55ff55"],
  ["light_purple", "#ff55ff"],
  ["red", "#ff5555"],
  ["white", "#ffffff"],
  ["yellow", "#ffff55"],
]);

export const dyes = new Map([
  ["black", "#1d1d21"],
  ["blue", "#3c44aa"],
  ["brown", "#835432"],
  ["cyan", "#169c9c"],
  ["gray", "#474f52"],
  ["green", "#5e7c16"],
  ["light_blue", "#3ab3da"],
  ["light_gray", "#9d9d97"],
  ["lime", "#80c71f"],
  ["magenta", "#c74ebd"],
  ["orange", "#f9801d"],
  ["pink", "#f38baa"],
  ["purple", "#8932b8"],
  ["red", "#b02e26"],
  ["white", "#f9fffe"],
  ["yellow", "#fed83d"],
]);

export function argumentColor(parser: string, label: string) {
  switch (parser) {
    case "color":
    case "team_color":
      return textColors.get(label);
    case "scoreboard_slot":
    case "objective_criteria":
      if (/^(?:sidebar\.team|teamkill|killedByTeam)\./.test(label))
        return textColors.get(label.slice(label.lastIndexOf(".") + 1));
  }
  return undefined;
}
