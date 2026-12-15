export interface ResourcePack {
  url: string;
  sha1: string;
  required: boolean;
}

export function supportsRequiredPack(version: string): boolean {
  const [major, minor] = version.split(".").map(Number);
  return major > 1 || (major === 1 && minor >= 17);
}

function unescapeProperty(value: string): string {
  return value.replace(/\\(?:u([0-9a-fA-F]{4})|(.))/g, (_, hex: string, escaped: string) => {
    if (hex) return String.fromCharCode(Number.parseInt(hex, 16));
    return ({ t: "\t", n: "\n", r: "\r", f: "\f" } as Record<string, string>)[escaped] ?? escaped;
  });
}

export function readResourcePack(properties: string): ResourcePack {
  const result = { url: "", sha1: "", required: false };
  let continued = "";
  for (const raw of properties.split(/\r\n?|\n/)) {
    const line = continued + raw.trimStart();
    if (!continued && /^[#!]/.test(line)) continue;
    const slashes = line.match(/\\+$/)?.[0].length ?? 0;
    if (slashes % 2) {
      continued = line.slice(0, -1);
      continue;
    }
    continued = "";
    const match =
      /^(resource-pack(?:-sha1)?|require-resource-pack)(?:[ \t]*[:=][ \t]*|[ \t]+|$)(.*)$/.exec(
        line,
      );
    if (!match) continue;
    const value = unescapeProperty(match[2]);
    if (match[1] === "resource-pack") result.url = value;
    if (match[1] === "resource-pack-sha1") result.sha1 = value;
    if (match[1] === "require-resource-pack") result.required = value.toLowerCase() === "true";
  }
  return result;
}

export function packProperties(properties: string, pack: ResourcePack): string {
  const url = pack.url.trim();
  const sha1 = url ? pack.sha1.trim().toLowerCase() : "";
  if (sha1 && !/^[0-9a-f]{40}$/.test(sha1)) throw new Error("local server: invalidPackHash");
  let href = "";
  if (url) {
    let parsed: URL;
    try {
      parsed = new URL(url);
    } catch {
      throw new Error("local server: invalidPackUrl");
    }
    if (
      !["https:", "http:"].includes(parsed.protocol) ||
      [...url].some((char) => char < " " || char === "\\")
    ) {
      throw new Error("local server: invalidPackUrl");
    }
    href = parsed.href;
  }
  // Java takes the last value. Preserve hand-edited settings, including continued lines.
  const current = properties.replace(
    /\r?\n\r?\n# Selene resource pack\r?\nresource-pack=[^\r\n]*\r?\nresource-pack-sha1=[^\r\n]*\r?\nrequire-resource-pack=(?:true|false)\r?\n$/,
    "",
  );
  const nl = current.includes("\r\n") ? "\r\n" : "\n";
  return [
    current,
    "",
    "# Selene resource pack",
    `resource-pack=${href}`,
    `resource-pack-sha1=${sha1}`,
    `require-resource-pack=${Boolean(url && pack.required)}`,
    "",
  ].join(nl);
}
