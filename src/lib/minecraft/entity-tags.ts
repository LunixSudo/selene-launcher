import type { Grammar } from "./grammar.ts";
import { effectData, itemTags } from "./item-tags.ts";
import { compound, list, type Tags, type Value } from "./nbt-schema.ts";

const containers = new Set([
  "chest",
  "trapped_chest",
  "barrel",
  "hopper",
  "dropper",
  "dispenser",
  "furnace",
  "blast_furnace",
  "smoker",
  "brewing_stand",
  "crafter",
  "chiseled_bookshelf",
  "campfire",
  "soul_campfire",
]);
const notLiving = new Set([
  "area_effect_cloud",
  "block_display",
  "falling_block",
  "interaction",
  "item",
  "item_display",
  "item_frame",
  "glow_item_frame",
  "lightning_bolt",
  "marker",
  "painting",
  "text_display",
  "tnt",
  "experience_orb",
  "arrow",
  "spectral_arrow",
  "trident",
  "snowball",
  "egg",
  "ender_pearl",
  "fireball",
  "firework_rocket",
  "ender_crystal",
  "end_crystal",
  "wind_charge",
]);
const slots = ["mainhand", "offhand", "feet", "legs", "chest", "head", "body", "saddle"];

function equipment(value: Value) {
  return compound(Object.fromEntries(slots.map((slot) => [slot, value])));
}

export function itemStack(grammar: Grammar, inventory = false) {
  const fields: Tags = {
    id: { registry: "item" },
    Slot: inventory ? "number" : undefined,
  };
  if (grammar.supports("1.20.5")) {
    fields.count = "number";
    fields.components = "components";
  } else {
    fields.Count = "number";
    fields.tag = itemTags(grammar, "");
    if (grammar.legacy) fields.Damage = "number";
  }
  return compound(fields);
}

function attributes(grammar: Grammar) {
  const registry = { registry: "attribute" };
  return grammar.supports("1.21")
    ? list(
        compound({
          id: registry,
          base: "number",
          modifiers: list(
            compound({
              id: "string",
              amount: "number",
              operation: { choices: ["add_value", "add_multiplied_base", "add_multiplied_total"] },
            }),
          ),
        }),
      )
    : list(
        compound({
          Name: registry,
          Base: "number",
          Modifiers: list(compound({ Name: "string", Amount: "number", Operation: "number" })),
        }),
      );
}

export function entityTags(grammar: Grammar, raw?: string) {
  const id = raw?.replace(/^minecraft:/, "").toLowerCase();
  const tags: Tags = {
    Pos: list("number"),
    Motion: list("number"),
    Rotation: list("number"),
    Fire: "number",
    Air: "number",
    Invulnerable: "boolean",
    OnGround: "boolean",
    CustomName: grammar.supports("1.21.5") ? "text" : "string",
    CustomNameVisible: "boolean",
  };
  if (!id) tags.id = { registry: "entity_type" };
  if (grammar.supports("1.8")) tags.Silent = "boolean";
  if (grammar.supports("1.9")) {
    tags.Glowing = "boolean";
    tags.Tags = list("string");
    tags.Passengers = list(compound({ ...tags, id: { registry: "entity_type" } }));
  }
  if (grammar.supports("1.10") || id === "armor_stand") tags.NoGravity = "boolean";
  if (!id || id === "item" || id.endsWith("item_frame") || id === "item_display") {
    tags[id === "item_display" ? "item" : "Item"] = itemStack(grammar);
    if (id === "item") {
      tags.Age = "number";
      tags.PickupDelay = "number";
    }
  }
  if (id && (notLiving.has(id) || /_(?:boat|raft|minecart)$/.test(id) || id === "minecart"))
    return compound(tags);
  tags.Health = "number";
  tags.AbsorptionAmount = "number";
  tags.HurtTime = "number";
  tags[grammar.supports("1.20.2") ? "active_effects" : "ActiveEffects"] = list(effectData(grammar));
  tags[grammar.supports("1.21") ? "attributes" : "Attributes"] = attributes(grammar);
  if (!id || id === "player") {
    tags.Inventory = list(itemStack(grammar, true));
    tags.SelectedItem = itemStack(grammar);
    tags.SelectedItemSlot = "number";
    tags.EnderItems = list(itemStack(grammar, true));
    tags.XpLevel = "number";
    tags.XpTotal = "number";
    tags.foodLevel = "number";
  }
  if (id !== "player") {
    if (grammar.supports("1.21.5")) {
      tags.equipment = equipment(itemStack(grammar));
      if (id !== "armor_stand") tags.drop_chances = equipment("number");
    } else if (grammar.supports("1.9")) {
      tags.HandItems = list(itemStack(grammar));
      tags.ArmorItems = list(itemStack(grammar));
      if (id !== "armor_stand") {
        tags.HandDropChances = list("number");
        tags.ArmorDropChances = list("number");
      }
    } else tags.Equipment = list(itemStack(grammar));
    if (id === "armor_stand") {
      tags.NoBasePlate = "boolean";
      tags.ShowArms = "boolean";
      tags.Small = "boolean";
      tags.Marker = "boolean";
      tags.Invisible = "boolean";
      tags.Pose = compound(
        Object.fromEntries(
          ["Head", "Body", "LeftLeg", "RightLeg", "LeftArm", "RightArm"].map((key) => [
            key,
            list("number"),
          ]),
        ),
      );
    } else {
      if (grammar.supports("1.8")) tags.NoAI = "boolean";
      tags.PersistenceRequired = "boolean";
      tags.CanPickUpLoot = "boolean";
    }
  }
  if (id === "zombie" || id === "zombie_villager" || id === "husk" || id === "drowned")
    tags.IsBaby = "boolean";
  if (id === "creeper") {
    tags.powered = "boolean";
    tags.ignited = "boolean";
    tags.ExplosionRadius = "number";
    tags.Fuse = "number";
  }
  return compound(tags);
}

export function blockTags(grammar: Grammar, raw?: string) {
  const id = raw?.replace(/^minecraft:/, "").split("[", 1)[0];
  const fields: Tags = {};
  if (!id) fields.id = { registry: "block_entity_type" };
  if (!id || containers.has(id) || id.endsWith("shulker_box")) {
    fields.Items = list(itemStack(grammar, true));
    fields.CustomName = grammar.supports("1.21.5") ? "text" : "string";
    if (grammar.supports("1.9")) {
      fields.LootTable = { registry: "loot_table" };
      fields.LootTableSeed = "number";
    }
  }
  if (!id || id === "spawner") {
    for (const name of [
      "Delay",
      "MinSpawnDelay",
      "MaxSpawnDelay",
      "MaxNearbyEntities",
      "RequiredPlayerRange",
      "SpawnCount",
      "SpawnRange",
    ])
      fields[name] = "number";
    const entity = entityTags(grammar);
    fields.SpawnData = grammar.supports("1.18") ? compound({ entity }) : entity;
  }
  if (!id || id.endsWith("_sign")) {
    if (grammar.supports("1.20")) {
      const side = compound({
        messages: list(grammar.supports("1.21.5") ? "text" : "string"),
        has_glowing_text: "boolean",
        color: "dye",
      });
      fields.front_text = side;
      fields.back_text = side;
      fields.is_waxed = "boolean";
    } else for (const name of ["Text1", "Text2", "Text3", "Text4"]) fields[name] = "string";
  }
  if (!Object.keys(fields).length) return;
  return compound(fields);
}
