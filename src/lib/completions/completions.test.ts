import { CompletionContext, closeBrackets, insertBracket } from "@codemirror/autocomplete";
import { history, undo, undoDepth } from "@codemirror/commands";
import { EditorState } from "@codemirror/state";
import { assert, expect, test } from "vitest";
import { editorLanguage, loadEditorLanguage } from "../editor-languages.ts";
import { compoundEdit } from "./functions.ts";
import { loadProvider } from "./index.ts";
import { parseCursor } from "./test-cursor.ts";

async function suggestions(
  path: string,
  source: string,
  version = "1.21.4",
  explicit = false,
  readonly = false,
) {
  const { doc, pos } = parseCursor(source);
  const state = EditorState.create({
    doc,
    selection: { anchor: pos },
    extensions: [EditorState.readOnly.of(readonly), await loadEditorLanguage(editorLanguage(path))],
  });
  const provider = await loadProvider(editorLanguage(path), path, version);
  return provider.complete(new CompletionContext(state, pos, explicit));
}

test("completion fixtures have a single cursor at a UTF-16 offset", () => {
  expect(parseCursor("🌙|night")).toEqual({ doc: "🌙night", pos: 2 });
  expect(() => parseCursor("night")).toThrow("exactly one cursor");
  expect(() => parseCursor("n|ight|")).toThrow("exactly one cursor");
});

test("properties follow the server version and do not duplicate delimiters or keys", async () => {
  const path = "folder\\Server.properties";
  const key = await suggestions(path, "diffi|");
  expect(key?.options).toMatchObject([{ label: "difficulty", apply: "difficulty=" }]);
  expect((await suggestions(path, "diffi|ulty = hard"))?.options[0]?.apply).toBe("difficulty");
  expect((await suggestions(path, "difficulty=pea|"))?.options[0]?.label).toBe("peaceful");
  expect((await suggestions(path, "gamemode = cr|"))?.options[0]?.label).toBe("creative");
  expect((await suggestions(path, "allow-flight: f|"))?.options[0]?.label).toBe("false");
  expect(await suggestions(path, "motd=old\ndifficulty=easy\ndiffi|")).toBeNull();
  expect(await suggestions(path, "#gamemo|")).toBeNull();
  expect(await suggestions(path, "!gamemode=su|")).toBeNull();
  expect(await suggestions(path, "motd=more\\\n  gamemo|")).toBeNull();
  expect(
    await suggestions(path, "rcon.password=test\nrcon.password=te|", "1.21.4", true),
  ).toBeNull();
  expect(await suggestions(path, "enable-command-bl|", "26.4.1")).toBeNull();
  expect((await suggestions(path, "enable-command-bl|"))?.options[0]?.label).toBe(
    "enable-command-block",
  );
  expect(await suggestions(path, "gamem|", "1.21.4", true, true)).toBeNull();
});

test("properties respect the value delimiter, comments and world presets", async () => {
  const file = "server.properties";
  const result = await suggestions(file, "difficulty:ha|rd");
  expect(result).toMatchObject({ from: 11, to: 15, options: [{ apply: "hard" }] });
  expect((await suggestions(file, "# info\\\ngamem|"))?.options[0]?.apply).toBe("gamemode=");
  expect((await suggestions(file, "level-type=fl|"))?.options[0]?.apply).toBe("minecraft:flat");
  expect((await suggestions(file, "level-type=minecraft\\:la|"))?.options[0]?.apply).toBe(
    "minecraft\\:large_biomes",
  );
  expect((await suggestions(file, "level-type=la|", "1.18.2"))?.options[0]?.apply).toBe(
    "largebiomes",
  );
  expect((await suggestions(file, "level-type=flat_|", "26.2"))?.options[0]?.apply).toBe(
    "minecraft:flat_all_dimensions",
  );
  expect(await suggestions(file, "level-type=flat_|", "26.1")).toBeNull();
  expect(await suggestions(file, "max-players=|")).toBeNull();
});

test("data pack functions use the same commands and preserve following syntax", async () => {
  const result = await suggestions(
    "try.mcfunction",
    "execute as @a at @s run effect give @s spe|d 3 2 true",
  );
  expect(result?.options[0]).toMatchObject({ label: "speed", apply: "speed" });
  expect(result?.to).toBe("execute as @a at @s run effect give @s sped".length);
  expect((await suggestions("try.mcfunction", "gamemode cre|"))?.options[0]?.apply).toBe(
    "creative ",
  );
  expect((await suggestions("try.mcfunction", "$give $(player) dia|"))?.options[0]?.label).toBe(
    "diamond",
  );
  expect(await suggestions("try.mcfunction", "# execute ga|")).toBeNull();
  expect(await suggestions("try.mcfunction", "    |")).toBeNull();
  expect(await suggestions("try.mcfunction", "give @s stone |")).toBeNull();
  expect((await suggestions("try.mcfunction", "give @s sto|"))?.options[0]).toMatchObject({
    apply: "stone ",
    follow: false,
  });
  expect((await suggestions("try.mcfunction", "effect give @s spe|"))?.options[0]).toMatchObject({
    apply: "speed ",
    follow: true,
  });
  expect((await suggestions("try.mcfunction", "    |", "1.21.4", true))?.options.length).toBe(84);
});

test("metadata and plugin manifests scope fields to their actual parent", async () => {
  expect((await suggestions("plugin.yml", "comm|"))?.options[0]?.apply).toBe("commands: ");
  expect((await suggestions("plugin.yml", "commands:\n  home:\n    usa|"))?.options[0]?.apply).toBe(
    "usage: ",
  );
  expect(await suggestions("plugin.yml", "usa|")).toBeNull();
  expect(await suggestions("plugin.yml", "website: http://ex|")).toBeNull();
  expect(
    (await suggestions("plugin.yml", "permissions:\n  project.home:\n    default: o|"))?.options[0]
      ?.label,
  ).toBe("op");
  expect((await suggestions("pack.mcmeta", '{ "pack": { "pack_f|" } }'))?.options[0]?.apply).toBe(
    '"pack_format": ',
  );
  expect((await suggestions("fabric.mod.json", '{ "sche|": 1 }'))?.options[0]?.apply).toBe(
    '"schemaVersion"',
  );
  expect(await suggestions("fabric.mod.json", '{ "name": "sche|" }')).toBeNull();
  expect((await suggestions("META-INF/mods.toml", "[[mods]]\ndisplayN|"))?.options[0]?.apply).toBe(
    "displayName = ",
  );
});

test("programming language completions follow the selected parser", async () => {
  expect(
    (await suggestions("Main.java", "publi|"))?.options.some((o) => o.label === "public"),
  ).toBe(true);
  expect((await suggestions("events.sk", "on jo|"))?.options[0]?.label).toBe("on join");
  expect(
    (await suggestions("src/Server.kt", "overri|"))?.options.some((o) => o.label === "override"),
  ).toBe(true);
  expect(await suggestions("Main.java", "   |")).toBeNull();
  expect(await suggestions("Main.java", "// pub|")).toBeNull();
  expect(await suggestions(".env", "KEY=te|")).toBeNull();
});

test("typing a bracket in a function pairs it once and leaves message quotes alone", async () => {
  const extensions = [await loadEditorLanguage("MCFunction"), closeBrackets()];
  for (const [open, close] of [
    ["[", "]"],
    ["{", "}"],
    ["(", ")"],
  ] as const) {
    const state = EditorState.create({ extensions });
    const typing = insertBracket(state, open)?.state;
    expect(typing?.doc.toString()).toBe(open + close);
    assert.isDefined(typing);
    const finish = insertBracket(typing, close)?.state;
    expect(finish?.doc.toString()).toBe(open + close);
    expect(finish?.selection.main.head).toBe(2);
  }
  const chat = EditorState.create({ extensions, doc: "say ", selection: { anchor: 4 } });
  expect(insertBracket(chat, '"')).toBeNull();
  expect(insertBracket(chat, "'")).toBeNull();
});

test("completing a compound creates a tracked pair with a single undo step", async () => {
  const extensions = [await loadEditorLanguage("MCFunction"), closeBrackets(), history()];
  for (const [prefix, typed, name] of [
    ["particle ", "minecraft:dus", "minecraft:dust"],
    ["function tools:welcome ", "", ""],
  ] as const) {
    const doc = prefix + typed;
    const selection = { anchor: doc.length };
    const state = EditorState.create({ doc, selection, extensions });
    const after = state.update(compoundEdit(state, name, prefix.length, doc.length)).state;
    const text = `${prefix}${name}{}`;
    expect(after.doc.toString()).toBe(text);
    expect(after.selection.main.head).toBe(text.length - 1);
    expect(undoDepth(after)).toBe(1);
    const closed = insertBracket(after, "}")?.state;
    expect(closed?.doc.toString()).toBe(text);
    expect(closed?.selection.main.head).toBe(text.length);
    expect(
      undo({
        state: after,
        dispatch: (tr) => {
          expect(tr.state.doc.toString()).toBe(doc);
          expect(tr.state.selection.main.head).toBe(doc.length);
        },
      }),
    ).toBe(true);
  }
});

test("numeric hints work between brackets and leave existing values alone", async () => {
  const provider = await loadProvider("MCFunction", "color.mcfunction", "1.21.4");
  function hint(input: string) {
    const { doc, pos } = parseCursor(input);
    const state = EditorState.create({ doc, selection: { anchor: pos } });
    const label = provider.hint?.(state);
    expect(state.doc.toString()).toBe(doc);
    return label;
  }
  expect(hint("particle dust{color:[|]}")).toBe("<red>");
  expect(hint("particle dust{color:[1,|]}")).toBe("<green>");
  expect(hint("particle dust{color:[1,0,|]}")).toBe("<blue>");
  expect(hint("particle dust{color:[1,0,0],scale:|}")).toBe("<scale>");
  expect(hint("particle dust{color:[1,0,0],scale:|1}")).toBeUndefined();
  expect(hint("give @s diamond_sword |42")).toBeUndefined();
});

test("function continuations keep indentation, the previous line and suffix intact", async () => {
  const path = "test.mcfunction";
  const wrapped = "execute as @a \\   \n    at @s run \\\n   effect give @s spe|d 3";
  const match = await suggestions(path, wrapped);
  expect(match?.options[0]?.apply).toBe("speed");
  expect(match?.from).toBe(wrapped.indexOf("spe"));
  expect(match?.to).toBe(wrapped.indexOf("d 3"));
  const partial = "give @s diam\\\n  ond_sw|";
  const item = await suggestions(path, partial);
  expect(item?.from).toBe(partial.indexOf("ond_sw"));
  expect(item?.options[0]).toMatchObject({ label: "diamond_sword", apply: "ond_sword " });
  const simple = "effect give @s \\\n    rege|";
  expect((await suggestions(path, simple, "1.20.2"))?.options[0]?.label).toBe("regeneration");
  expect(await suggestions(path, simple, "1.20.1")).toBeNull();
  expect((await suggestions(path, "# give @s \\\n   gamemo|"))?.options[0]?.label).toBe("gamemode");
  expect(await suggestions(path, "execute as @a \\\n    # gamemo|")).toBeNull();
});

test("function macros only suggest parameter names used by real macro lines", async () => {
  const path = "test.mcfunction";
  const source =
    "# $(ignored)\nsay $(unrelated)\n$give $(player) $(item)\n$effect give $(player) speed $(duration)\n$say $(pl|x)";
  const result = await suggestions(path, source);
  expect(result?.options.map((x) => x.label)).toEqual(["$(player)"]);
  expect(result?.from).toBe(source.indexOf("$(pl|"));
  expect(result?.to).toBe(source.length - 1);
  const keys = await suggestions(path, `${source.split("$say")[0]}$say $(|`);
  expect(keys?.options.map((x) => x.label)).toEqual(["$(duration)", "$(item)", "$(player)"]);
  expect(await suggestions(path, "$give $(player) dia|", "1.20.1")).toBeNull();
  expect(await suggestions(path, "$give $(player) diamond\nsay $(pl|")).toBeNull();
  expect(
    (await suggestions(path, "$give $(player) diamond\n$execute as \\\n  $(pl|"))?.options[0]
      ?.apply,
  ).toBe("$(player)");
});
