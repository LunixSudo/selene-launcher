use std::io::Write;

use flate2::{Compression, write::GzEncoder};
use zip::{ZipWriter, write::SimpleFileOptions};

use super::*;

fn make_file(root: &Path, relative: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"{}").unwrap();
}

fn level(world: &Path, enabled: &[&str]) {
    let data = serde_json::json!({
        "Data": {"DataPacks": {"Enabled": enabled}, "LevelName": "test"}
    });
    write_nbt(&world.join("level.dat"), &data);
}

fn write_nbt(path: &Path, data: &serde_json::Value) {
    let mut encoder = GzEncoder::new(File::create(path).unwrap(), Compression::fast());
    encoder
        .write_all(&fastnbt::to_bytes(data).unwrap())
        .unwrap();
    encoder.finish().unwrap();
}

#[test]
fn suggests_storage_and_random_sequence_ids_without_their_values() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("server.properties"), "").unwrap();
    let world = temp.path().join("world");
    let data = world.join("data");
    fs::create_dir_all(data.join("minecraft")).unwrap();
    fs::create_dir_all(data.join("city")).unwrap();
    let storage = |key: &str| {
        serde_json::json!({
            "data": {"contents": {
                key: {"description":"only the ID belongs in the list"},
                "bad name":{}, "tag\nsay hello":{}, "../path":{}
            }}
        })
    };
    write_nbt(
        &data.join("command_storage_city.dat"),
        &storage("tools/old"),
    );
    write_nbt(
        &data.join("command_storage_minecraft.dat"),
        &storage("settings"),
    );
    write_nbt(
        &data.join("city/command_storage.dat"),
        &storage("tools/new"),
    );
    write_nbt(
        &data.join("command_storage_bad name.dat"),
        &storage("wrong"),
    );
    fs::write(data.join("command_storage_extra.dat"), b"broken").unwrap();
    let sequences = |name: &str| {
        serde_json::json!({
            "data":{"sequences":{name: {}, "invalid name":{}, "missing_namespace":{}}}
        })
    };
    write_nbt(
        &data.join("random_sequences.dat"),
        &sequences("minecraft:rain"),
    );
    write_nbt(
        &data.join("minecraft/random_sequences.dat"),
        &sequences("city:weather"),
    );

    let old = command_resources(temp.path(), "1.21.4");
    assert_eq!(
        old.registries["storage"],
        BTreeSet::from(["city:tools/old".into(), "settings".into()])
    );
    assert_eq!(old.registries["sequence"], BTreeSet::from(["rain".into()]));
    assert!(!format!("{old:?}").contains("description"));
    let current = command_resources(temp.path(), "26.1");
    assert_eq!(
        current.registries["storage"],
        BTreeSet::from(["city:tools/new".into()])
    );
    assert_eq!(
        current.registries["sequence"],
        BTreeSet::from(["city:weather".into()])
    );
    assert!(
        !command_resources(temp.path(), "1.14.4")
            .registries
            .contains_key("storage")
    );
    assert!(
        !command_resources(temp.path(), "1.19.4")
            .registries
            .contains_key("sequence")
    );
}

#[test]
fn reads_only_the_current_scoreboard_and_boss_bar_ids() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let world = root.join("world");
    fs::create_dir_all(world.join("data/minecraft")).unwrap();
    fs::write(root.join("server.properties"), "").unwrap();
    let board = |name| {
        serde_json::json!({
            "data": {
                "Objectives": [
                    {"Name": name, "CriteriaName": "dummy", "DisplayName": "Title"},
                    {"Name": "Vote", "CriteriaName": "trigger"},
                    {"Name": "bad\nname", "CriteriaName":"test"}
                ],
                "Teams": [{"Name": "Blue", "Players": ["Member"]}],
                "PlayerScores": [{"Name":"Someone","Score":42,"Objective":"Old"}]
            }
        })
    };
    write_nbt(&world.join("data/scoreboard.dat"), &board("Old"));
    write_nbt(
        &world.join("data/minecraft/scoreboard.dat"),
        &board("Today"),
    );
    write_nbt(
        &world.join("level.dat"),
        &serde_json::json!({
            "Data":{"CustomBossEvents":{"minecraft:storm":{"Name":"Rain"},"bad;id":{}}}
        }),
    );
    write_nbt(
        &world.join("data/minecraft/custom_boss_events.dat"),
        &serde_json::json!({
            "data":{"event:city/storm":{"Name":"Storm"}}
        }),
    );
    for (version, objective, bar) in [
        ("1.21.4", "Old", "storm"),
        ("26.1", "Today", "event:city/storm"),
    ] {
        let index = command_resources(root, version);
        assert_eq!(
            index.registries["objective"],
            BTreeSet::from([objective.to_owned(), "Vote".to_owned()])
        );
        assert_eq!(
            index.registries["team"],
            BTreeSet::from(["Blue".to_owned()])
        );
        assert_eq!(
            index.registries["trigger"],
            BTreeSet::from(["Vote".to_owned()])
        );
        assert_eq!(
            index.registries["bossbar"],
            BTreeSet::from([bar.to_owned()])
        );
        assert_eq!(index.registries.len(), 4);
    }
    fs::write(world.join("data/scoreboard.dat"), b"broken").unwrap();
    let index = command_resources(root, "1.21.4");
    assert!(!index.registries.contains_key("objective"));
    assert!(index.registries["bossbar"].contains("storm"));
}

fn pack(path: &Path, entries: &[&str]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for name in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(b"{}").unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn indexes_slot_sources_and_number_providers_only_for_compatible_worlds() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("server.properties"), "").unwrap();
    let world = root.join("world");
    for folder in ["shared", "disabled"] {
        let pack = world.join("datapacks").join(folder);
        make_file(&pack, "pack.mcmeta");
        for name in [
            "slot_source/tools/hand.json",
            "tags/slot_source/hands.json",
            "context_int_provider/rewards.json",
            "context_float_provider/chance.json",
            "slot_source/wrong.txt",
        ] {
            make_file(&pack.join("data").join(folder), name);
        }
    }
    level(&world, &["file/shared"]);
    for version in ["1.21.11", "26.2"] {
        assert!(command_resources(root, version).registries.is_empty());
    }
    let index = command_resources(root, "26.3");
    assert_eq!(
        index.registries["slot_source"],
        BTreeSet::from(["shared:tools/hand".to_owned(), "#shared:hands".to_owned()])
    );
    assert_eq!(
        index.registries["context_int_provider"],
        BTreeSet::from(["shared:rewards".to_owned()])
    );
    assert_eq!(
        index.registries["context_float_provider"],
        BTreeSet::from(["shared:chance".to_owned()])
    );
}

#[test]
fn indexes_tag_names_for_the_active_data_pack_layout() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("server.properties"), "").unwrap();
    let world = root.join("world");
    let pack = world.join("datapacks/nature");
    make_file(&pack, "pack.mcmeta");
    for path in [
        "tags/fluids/old.json",
        "tags/fluid/flows.json",
        "tags/game_events/legacy.json",
        "tags/game_event/noise.json",
        "tags/point_of_interest_type/busy.json",
        "tags/worldgen/world_preset/presets.json",
        "tags/potion/drinks.json",
        "tags/block_sound_set/stones.json",
        "tags/villager_trade/farmer/new.json",
        "villager_trade/farmer/fruit.json",
        "worldgen/flat_level_generator_preset/sky.json",
        "game_event/wrong.json",
        "fluid/wrong.json",
    ] {
        make_file(&pack.join("data/city"), path);
    }
    level(&world, &["file/nature"]);
    for (version, water, sound) in [("1.20.4", "old", "legacy"), ("26.4.1", "flows", "noise")] {
        let index = command_resources(root, version);
        assert_eq!(
            index.registries["fluid"],
            BTreeSet::from([format!("#city:{water}")])
        );
        assert_eq!(
            index.registries["game_event"],
            BTreeSet::from([format!("#city:{sound}")])
        );
    }
    let index = command_resources(root, "26.4.1");
    for (key, name) in [
        ("point_of_interest_type", "#city:busy"),
        ("worldgen/world_preset", "#city:presets"),
        ("potion", "#city:drinks"),
        ("block_sound_set", "#city:stones"),
        ("villager_trade", "#city:farmer/new"),
        ("villager_trade", "city:farmer/fruit"),
        ("worldgen/flat_level_generator_preset", "city:sky"),
    ] {
        assert!(index.registries[key].contains(name), "{key} {name}");
    }
}

#[test]
fn uses_the_configured_world_and_only_enabled_data_packs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("server.properties"), "level-name=My World\n").unwrap();
    let world = root.join("My World");
    let packs = world.join("datapacks");
    make_file(root, "world/datapacks/other/pack.mcmeta");
    make_file(
        root,
        "world/datapacks/other/data/other/function/wrong.mcfunction",
    );
    for name in [
        "tools/pack.mcmeta",
        "tools/data/tools/function/spawn/hub.mcfunction",
        "tools/data/tools/functions/old.mcfunction",
        "tools/data/tools/tags/function/welcome.json",
        "tools/data/tools/tags/block/tiles.json",
        "tools/data/minecraft/tags/item/gems.json",
        "tools/data/tools/recipe/gold.json",
        "tools/data/tools/predicate/check.json",
        "tools/data/tools/worldgen/biome/cold.json",
        "tools/data/tools/structure/castle.nbt",
        "tools/data/tools/trim_material/crystal.json",
        "tools/data/tools/trim_pattern/valley.json",
        "tools/data/tools/jukebox_song/song.json",
        "tools/data/tools/unknown/password.txt",
        "tools/data/Upper/function/test.mcfunction",
        "disabled/pack.mcmeta",
        "disabled/data/off/function/not_enabled.mcfunction",
        "ignored/data/off/function/no_metadata.mcfunction",
        "damaged.zip",
    ] {
        make_file(&packs, name);
    }
    pack(
        &packs.join("Город 2.zip"),
        &[
            "pack.mcmeta",
            "data/city/function/lobby.mcfunction",
            "data/tools/function/spawn/hub.mcfunction",
            "data/secret/function/../other.mcfunction",
            "data/secret/function/evil name.mcfunction",
            "data/secret/function/hidden.txt",
        ],
    );
    level(&world, &["vanilla", "file/tools", "file/Город 2.zip"]);
    let index = command_resources(root, "1.21.4");
    assert_eq!(index.packs.len(), 3);
    assert_eq!(index.packs["file/disabled"], Some(false));
    assert_eq!(index.packs["file/tools"], Some(true));
    assert_eq!(index.packs["file/Город 2.zip"], Some(true));
    assert_eq!(
        index.registries["function"]
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["#tools:welcome", "city:lobby", "tools:spawn/hub"]
    );
    for (key, value) in [
        ("block", "#tools:tiles"),
        ("item", "#gems"),
        ("recipe", "tools:gold"),
        ("predicate", "tools:check"),
        ("worldgen/biome", "tools:cold"),
        ("structure", "tools:castle"),
        ("trim_material", "tools:crystal"),
        ("trim_pattern", "tools:valley"),
        ("jukebox_song", "tools:song"),
    ] {
        assert!(index.registries[key].contains(value), "{key} {value}");
    }
    assert_eq!(index.registries.len(), 10);
}

#[test]
fn recognizes_older_function_paths_and_rejects_an_invalid_level_directory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("server.properties"), "").unwrap();
    make_file(root, "world/data/functions/quests/dawn.mcfunction");
    make_file(root, "world/datapacks/b/pack.mcmeta");
    make_file(
        root,
        "world/datapacks/b/data/quests/functions/dusk.mcfunction",
    );
    make_file(
        root,
        "world/datapacks/b/data/quests/tags/functions/evening.json",
    );
    make_file(
        root,
        "world/datapacks/b/data/quests/function/new.mcfunction",
    );
    assert!(command_resources(root, "1.11.2").registries.is_empty());
    let first = command_resources(root, "1.12.2");
    assert_eq!(first.registries["function"].len(), 1);
    assert!(first.registries["function"].contains("quests:dawn"));
    let old = command_resources(root, "1.20.6");
    assert_eq!(old.packs["file/b"], None);
    assert_eq!(old.registries["function"].len(), 2);
    assert!(old.registries["function"].contains("quests:dusk"));
    assert!(old.registries["function"].contains("#quests:evening"));
    fs::write(root.join("server.properties"), "level-name=../elsewhere").unwrap();
    assert!(command_resources(root, "1.20.6").registries.is_empty());
}

#[test]
fn limits_nested_paths_and_never_uses_names_as_commands() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("server.properties"), "").unwrap();
    let packs = root.join("world/datapacks");
    fs::create_dir_all(&packs).unwrap();
    pack(
        &packs.join("limits.zip"),
        &[
            "pack.mcmeta",
            "data/map/function/ok.mcfunction",
            "data/map/function/./invalid.mcfunction",
            "data/map/function/sub//hidden.mcfunction",
            "data/map/function/say\nstop.mcfunction",
            "data/map/function/invalid:colon.mcfunction",
            "data/map/function/a\\b.mcfunction",
            "data/map/function/#tag.mcfunction",
        ],
    );
    make_file(&packs, "bad;name/pack.mcmeta");
    make_file(&packs, "bad;name/data/map/function/unsafe.mcfunction");
    let index = command_resources(root, "26.4.1");
    assert_eq!(index.packs.len(), 1);
    assert_eq!(index.registries["function"].len(), 1);
    assert!(index.registries["function"].contains("map:ok"));
}

#[test]
fn collects_only_macro_keys_in_enabled_packs_for_supporting_versions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("server.properties"), "").unwrap();
    let packs = root.join("world/datapacks");
    for name in ["tools", "other", "disabled"] {
        make_file(&packs, &format!("{name}/pack.mcmeta"));
    }
    let script = concat!(
        "# $(from_comment)\n",
        "say $(literal)\n",
        "$execute as $(player) run \\\n",
        "  say $(message) $(player) $(wrong tag) $(name;stop)\n",
        "say anonymous payload\n"
    );
    for path in [
        "tools/data/map/function/welcome.mcfunction",
        "tools/data/map/functions/welcome.mcfunction",
        "disabled/data/map/function/disabled.mcfunction",
        "tools/data/map/function/shared.mcfunction",
        "other/data/map/function/shared.mcfunction",
    ] {
        make_file(&packs, path);
        fs::write(packs.join(path), script).unwrap();
    }
    let large = "tools/data/map/function/large.mcfunction";
    make_file(&packs, large);
    fs::write(
        packs.join(large),
        format!("{script}{}", " ".repeat(128 * 1024)),
    )
    .unwrap();
    let mut zip = ZipWriter::new(File::create(packs.join("town.zip")).unwrap());
    for (name, text) in [
        ("pack.mcmeta", "{}"),
        (
            "data/map/function/frost.mcfunction",
            "$give $(who) snowball $(count)\n",
        ),
        (
            "data/map/tags/function/frost.json",
            "$say $(not_a_function)",
        ),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    level(
        &root.join("world"),
        &["file/tools", "file/other", "file/town.zip"],
    );
    let current = command_resources(root, "1.21.4");
    assert!(current.registries["function"].contains("map:large"));
    let json = serde_json::to_value(&current).unwrap();
    assert_eq!(
        json["parameters"],
        serde_json::json!({
            "map:welcome":["message","player"],
            "map:frost":["count","who"]
        })
    );
    assert!(!format!("{current:?}").contains("payload"));
    let earlier = serde_json::to_value(command_resources(root, "1.20.2")).unwrap();
    assert_eq!(
        earlier["parameters"]["map:welcome"],
        serde_json::json!(["message", "player"])
    );
    let before = serde_json::to_value(command_resources(root, "1.20.1")).unwrap();
    assert!(before.get("parameters").is_none());
}
