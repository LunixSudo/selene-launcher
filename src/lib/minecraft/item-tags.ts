import type { Grammar } from "./grammar.ts";
import { compound, list, type Tags } from "./nbt-schema.ts";

const hands = ["mainhand", "offhand"];
const armor = ["feet", "legs", "chest", "head"];
const potions = new Set(["potion", "splash_potion", "lingering_potion", "tipped_arrow"]);

export function effectData(grammar: Grammar) {
  return grammar.supports("1.20.2")
    ? compound({
        id: { registry: "mob_effect" },
        amplifier: "number",
        duration: "number",
        ambient: "boolean",
        show_particles: "boolean",
        show_icon: "boolean",
      })
    : compound({
        Id: "number",
        Amplifier: "number",
        Duration: "number",
        Ambient: "boolean",
        ShowParticles: grammar.supports("1.8") ? "boolean" : undefined,
        ShowIcon: grammar.supports("1.13") ? "boolean" : undefined,
      });
}

export function itemTags(grammar: Grammar, raw: string) {
  const item = raw.replace(/^minecraft:/, "");
  const enchantments = list(
    compound({
      id: grammar.legacy ? "number" : { registry: "enchantment" },
      lvl: "number",
    }),
  );
  const tags: Tags = {
    display: compound({
      Name: "string",
      Lore: list("string"),
      color: item.startsWith("leather_") ? "number" : undefined,
    }),
    [grammar.legacy ? "ench" : "Enchantments"]: enchantments,
    AttributeModifiers: list(
      compound({
        AttributeName: { registry: "attribute" },
        Name: "string",
        Amount: "number",
        Operation: "number",
        Slot: grammar.supports("1.9") ? { choices: [...hands, ...armor] } : undefined,
        ...(grammar.supports("1.16")
          ? { UUID: list("number") }
          : { UUIDMost: "number", UUIDLeast: "number" }),
      }),
    ),
    Unbreakable: "boolean",
    Damage: grammar.legacy ? undefined : "number",
    RepairCost: "number",
  };
  if (grammar.supports("1.8")) {
    tags.HideFlags = "number";
    tags.CanDestroy = list({ registry: "block", tags: !grammar.legacy });
    tags.CanPlaceOn = tags.CanDestroy;
  }
  if (grammar.supports("1.14")) tags.CustomModelData = "number";
  if (item === "enchanted_book") tags.StoredEnchantments = enchantments;
  if (potions.has(item)) {
    if (grammar.supports("1.9")) {
      tags.Potion = { registry: "potion" };
      if (grammar.supports("1.11")) tags.CustomPotionColor = "number";
    }
    tags[grammar.supports("1.20.2") ? "custom_potion_effects" : "CustomPotionEffects"] = list(
      effectData(grammar),
    );
  }
  if (item === "crossbow" && grammar.supports("1.14")) {
    tags.Charged = "boolean";
    tags.ChargedProjectiles = list(compound({ id: { registry: "item" }, Count: "number" }));
  }
  if (item === "writable_book" || item === "written_book") tags.pages = list("string");
  if (item === "written_book") {
    tags.author = "string";
    tags.title = "string";
    tags.generation = "number";
    tags.resolved = "boolean";
  }
  if (item === "player_head") tags.SkullOwner = compound({ Name: "string", Id: "string" });
  return compound(tags);
}
