import { expect, test } from "vitest";
import { shortcutCode } from "./shortcut-code.ts";

test("the physical key takes precedence over the current layout", () => {
  expect(shortcutCode({ code: "KeyP", key: "з", keyCode: 0 })).toBe("KeyP");
  expect(shortcutCode({ code: "KeyQ", key: "p", keyCode: 80 })).toBe("KeyQ");
});

test("WebView2 shortcuts also work without a hardware scan code", () => {
  expect(shortcutCode({ code: "", key: "з", keyCode: 80 })).toBe("KeyP");
  expect(shortcutCode({ code: "Unidentified", key: "З", keyCode: 80 })).toBe("KeyP");
  expect(shortcutCode({ code: "", key: "s", keyCode: 0 })).toBe("KeyS");
  expect(shortcutCode({ code: "", key: "Tab", keyCode: 9 })).toBe("Tab");
  expect(shortcutCode({ code: "", key: "+", keyCode: 187 })).toBe("Equal");
  expect(shortcutCode({ code: "", key: "0", keyCode: 48 })).toBe("Digit0");
});
