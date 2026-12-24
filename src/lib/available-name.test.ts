import { expect, test } from "vitest";
import { availableName } from "./available-name.ts";

test("the name preview ignores the edited item and fills the first gap", () => {
  const items = ["Луна", "ЛУНА (2)", "Луна (4)"].map((name, id) => ({ name, id: String(id) }));
  expect(availableName(" луна ", items)).toBe("луна (3)");
  expect(availableName("Луна (2)", items)).toBe("Луна (3)");
  expect(availableName("Луна", items, "0")).toBe("Луна");
  expect(availableName("Луна", items, "1")).toBe("Луна (2)");
  expect(availableName(" Звезда ", items)).toBe("Звезда");
});

test("numbering makes room for the suffix without splitting Unicode characters", () => {
  const name = "🌙".repeat(64);
  expect(availableName(name, [{ id: "1", name }])).toBe(`${"🌙".repeat(60)} (2)`);
});
