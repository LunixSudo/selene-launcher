use super::MAX_PATH;
use crate::loader::compare_versions;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layout {
    WorldFunctions,
    Plural,
    Singular { providers: bool },
}

impl Layout {
    pub(super) fn for_version(version: &str) -> Option<Self> {
        if compare_versions(version, "1.12").is_lt() {
            None
        } else if compare_versions(version, "1.13").is_lt() {
            Some(Self::WorldFunctions)
        } else if compare_versions(version, "1.21").is_lt() {
            Some(Self::Plural)
        } else {
            Some(Self::Singular {
                providers: compare_versions(version, "26.3").is_ge(),
            })
        }
    }

    fn registry(self, kind: &str) -> Option<&'static str> {
        match (self, kind) {
            (Self::Singular { providers: true }, "slot_source") => Some("slot_source"),
            (Self::Singular { providers: true }, "context_int_provider") => {
                Some("context_int_provider")
            }
            (Self::Singular { providers: true }, "context_float_provider") => {
                Some("context_float_provider")
            }
            (Self::Plural, "functions") | (Self::Singular { .. }, "function") => Some("function"),
            (Self::Plural, "advancements") | (Self::Singular { .. }, "advancement") => {
                Some("advancement")
            }
            (Self::Plural, "recipes") | (Self::Singular { .. }, "recipe") => Some("recipe"),
            (Self::Plural, "predicates") | (Self::Singular { .. }, "predicate") => {
                Some("predicate")
            }
            (Self::Plural, "loot_tables") | (Self::Singular { .. }, "loot_table") => {
                Some("loot_table")
            }
            (Self::Plural, "item_modifiers") | (Self::Singular { .. }, "item_modifier") => {
                Some("item_modifier")
            }
            (Self::Plural, "structures") | (Self::Singular { .. }, "structure") => {
                Some("structure")
            }
            (Self::Plural, "items") | (Self::Singular { .. }, "item") => Some("item"),
            (Self::Plural, "blocks") | (Self::Singular { .. }, "block") => Some("block"),
            (Self::Plural, "entity_types") | (Self::Singular { .. }, "entity_type") => {
                Some("entity_type")
            }
            (Self::Plural, "fluids") | (Self::Singular { .. }, "fluid") => Some("fluid"),
            (Self::Plural, "game_events") | (Self::Singular { .. }, "game_event") => {
                Some("game_event")
            }
            (_, "point_of_interest_type") => Some("point_of_interest_type"),
            (_, "potion") => Some("potion"),
            (_, "block_sound_set") => Some("block_sound_set"),
            (_, "villager_trade") => Some("villager_trade"),
            (_, "dimension") => Some("dimension"),
            (_, "damage_type") => Some("damage_type"),
            (_, "enchantment") => Some("enchantment"),
            (_, "dialog") => Some("dialog"),
            (_, "trim_material") => Some("trim_material"),
            (_, "trim_pattern") => Some("trim_pattern"),
            (_, "banner_pattern") => Some("banner_pattern"),
            (_, "jukebox_song") => Some("jukebox_song"),
            (_, "instrument") => Some("instrument"),
            (_, "painting_variant") => Some("painting_variant"),
            (_, "wolf_variant") => Some("wolf_variant"),
            (_, "cat_variant") => Some("cat_variant"),
            (_, "pig_variant") => Some("pig_variant"),
            (_, "cow_variant") => Some("cow_variant"),
            (_, "chicken_variant") => Some("chicken_variant"),
            (_, "frog_variant") => Some("frog_variant"),
            (_, "world_clock") => Some("world_clock"),
            (_, "timeline") => Some("timeline"),
            (_, "test_instance") => Some("test_instance"),
            (_, "worldgen/biome") => Some("worldgen/biome"),
            (_, "worldgen/structure") => Some("worldgen/structure"),
            (_, "worldgen/configured_structure_feature") => {
                Some("worldgen/configured_structure_feature")
            }
            (_, "worldgen/world_preset") => Some("worldgen/world_preset"),
            (_, "worldgen/flat_level_generator_preset") => {
                Some("worldgen/flat_level_generator_preset")
            }
            (_, "worldgen/feature") => Some("worldgen/feature"),
            (_, "worldgen/configured_feature") => Some("worldgen/configured_feature"),
            (_, "worldgen/template_pool") => Some("worldgen/template_pool"),
            _ => None,
        }
    }

    pub(super) fn entry(self, path: &str) -> Option<(&'static str, String)> {
        if path.len() > MAX_PATH || !path.split('/').all(valid_part) {
            return None;
        }
        let (namespace, rest) = path.split_once('/')?;
        let tagged = rest.starts_with("tags/");
        let (key, name) = if self == Self::WorldFunctions {
            ("function", rest.strip_suffix(".mcfunction")?)
        } else {
            let resource = rest.strip_prefix("tags/").unwrap_or(rest);
            let start = if resource.starts_with("worldgen/") {
                "worldgen/".len()
            } else {
                0
            };
            let split = start + resource[start..].find('/')?;
            let key = self.registry(&resource[..split])?;
            let extension = match (key, tagged) {
                ("function", false) => ".mcfunction",
                ("structure", false) => ".nbt",
                (
                    "item"
                    | "block"
                    | "entity_type"
                    | "fluid"
                    | "game_event"
                    | "point_of_interest_type"
                    | "potion",
                    false,
                ) => return None,
                _ => ".json",
            };
            (key, resource[split + 1..].strip_suffix(extension)?)
        };
        if !valid_part(name.rsplit('/').next()?) {
            return None;
        }
        let mut id = String::new();
        if self != Self::WorldFunctions && tagged {
            id.push('#');
        }
        if namespace != "minecraft" {
            id.push_str(namespace);
            id.push(':');
        }
        id.push_str(name);
        Some((key, id))
    }
}

pub(super) fn valid_part(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && name.bytes().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-' | b'.')
        })
}
