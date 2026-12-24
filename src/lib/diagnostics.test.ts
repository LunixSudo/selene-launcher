import { expect, test } from "vitest";
import { errorLocation, rejectionSummary } from "./diagnostics.ts";

test("arbitrary rejections stay out of the log even if they cannot be stringified", () => {
  const failed = { user: "private value", id: 1n };
  Object.assign(failed, { cause: failed });
  expect(rejectionSummary(failed)).toBe("object");
  expect(rejectionSummary("private value")).toBe("string");
  expect(rejectionSummary({ kind: "diskFull", message: "private value" })).toBe("diskFull");
  expect(rejectionSummary({ kind: "x=y", message: "private value" })).toBe("object");
});

test("keeps the script location without query parameters or local folders", () => {
  expect(errorLocation("https://example.test/a.js?a=b", 9, 17)).toBe("a.js:9:17");
  expect(errorLocation("C:\\Users\\Someone\\ui.js#fragment", 1, 2)).toBe("ui.js:1:2");
  const error = new Error();
  error.stack = "TypeError\n    at open (https://example.test/ui.js?name=Alice)";
  expect(rejectionSummary(error)).toBe("TypeError\n    at open (https://example.test/ui.js)");
});
