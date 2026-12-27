// Convert the privacy policy to plain text for the installer's license page.

import { readFileSync, writeFileSync } from "node:fs";

const POLICIES = [
  { from: "PRIVACY.md", to: "src-tauri/nsis/privacy/English.txt", why: "Why", sent: "Sent" },
  {
    from: "PRIVACY.ru.md",
    to: "src-tauri/nsis/privacy/Russian.txt",
    why: "Зачем",
    sent: "Передаётся",
  },
];
const TABLE_RULE = /^\| ?-/;
const BOM = String.fromCodePoint(0xfeff);

function inline(text) {
  return text
    .replace(/\*\*(.+?)\*\*/g, "$1")
    .replace(/`(.+?)`/g, "$1")
    .replace(/\[(.+?)\]\((.+?)\)/g, "$1 ($2)");
}

function plain(markdown, { why, sent }) {
  const source = markdown.trimEnd().split("\n");
  const lines = source.flatMap((line, index) => {
    // Skip the column headings. Each row already includes them as labels.
    if (TABLE_RULE.test(line) || TABLE_RULE.test(source[index + 1] ?? "")) {
      return [];
    }
    if (line.startsWith("|")) {
      const [service, reason, data] = line
        .slice(1, -1)
        .split("|")
        .map((cell) => inline(cell.trim()));
      return [`- ${service}. ${why}: ${reason}. ${sent}: ${data}.`];
    }
    return [inline(line.replace(/^#+ /, ""))];
  });
  // NSIS needs a byte order mark for UTF-8 and CRLF line endings on this page.
  return `${BOM}${lines.join("\r\n")}\r\n`;
}

for (const policy of POLICIES) {
  writeFileSync(policy.to, plain(readFileSync(policy.from, "utf8"), policy));
}
