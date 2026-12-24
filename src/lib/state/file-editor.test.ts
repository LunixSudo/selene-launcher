import { invoke } from "@tauri-apps/api/core";
import { assert, beforeEach, expect, test, vi } from "vitest";
import { FileEditor } from "./file-editor.svelte.ts";

const native = vi.hoisted(() => ({
  onCloseRequested: vi.fn(),
  destroy: vi.fn(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => native }));
vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: (key: string) => key }));

const original = { name: "Файл.js", text: "\uFEFFlet x = 1;\r\n", readOnly: false };

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(invoke).mockResolvedValueOnce(original);
});

test("passes only content to the native save and keeps edits made during the write", async () => {
  const editor = new FileEditor();
  await editor.load();
  expect(editor.saved.eol).toBe("CRLF");
  expect(editor.text).toBe("let x = 1;\n");
  editor.text = "let x = 2;\n";
  const writing = Promise.withResolvers<void>();
  vi.mocked(invoke).mockReturnValueOnce(writing.promise);
  const saving = editor.save();
  await editor.save();
  expect(invoke).toHaveBeenCalledTimes(2);
  expect(invoke).toHaveBeenLastCalledWith("save_editor_file", {
    original: original.text,
    text: "\uFEFFlet x = 2;\r\n",
  });
  editor.text = "let x = 3;\n";
  writing.resolve();
  await saving;
  expect(editor.dirty).toBe(true);
  await editor.save();
  expect(invoke).toHaveBeenLastCalledWith("save_editor_file", {
    original: "\uFEFFlet x = 2;\r\n",
    text: "\uFEFFlet x = 3;\r\n",
  });
  expect(editor.dirty).toBe(false);
});

test("a failed save or reload never drops the draft or changes its base", async () => {
  const editor = new FileEditor();
  await editor.load();
  editor.listening = true;
  editor.text = "draft";
  vi.mocked(invoke).mockRejectedValueOnce("editConflict").mockRejectedValueOnce("io");
  await editor.save();
  expect(editor.error).toBe("workbench.editConflict");
  editor.reload();
  expect(editor.confirm).toBe("reload");
  expect(invoke).toHaveBeenCalledTimes(2);
  await editor.discard();
  expect(editor.error).toBe("errors.io");
  expect(editor.text).toBe("draft");
  expect(editor.file).toEqual(original);
  expect(editor.dirty).toBe(true);
});

test("system close asks about unsaved text and releases its listener", async () => {
  const editor = new FileEditor();
  const off = vi.fn();
  native.onCloseRequested.mockResolvedValue(off);
  const unmount = editor.mount();
  await vi.waitFor(() => expect(editor.file).toEqual(original));
  const preventDefault = vi.fn();
  const close = native.onCloseRequested.mock.calls[0]?.[0];
  assert.isDefined(close);
  close({ preventDefault });
  expect(preventDefault).not.toHaveBeenCalled();
  editor.text = "draft";
  close({ preventDefault });
  expect(preventDefault).toHaveBeenCalledOnce();
  expect(editor.confirm).toBe("close");
  expect(native.destroy).not.toHaveBeenCalled();
  await editor.discard();
  expect(native.destroy).toHaveBeenCalledOnce();
  unmount();
  await Promise.resolve();
  expect(off).toHaveBeenCalledOnce();
});
