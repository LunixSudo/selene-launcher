"""Build offline completions from local Java Edition data generator reports."""

import argparse
import json
import re
from collections import defaultdict
from pathlib import Path
from zipfile import ZipFile

OUTPUT = Path(__file__).resolve().parents[1] / "src/lib/minecraft/data"
REGISTRIES = set("""
    item block entity_type mob_effect enchantment particle_type sound_event attribute
    point_of_interest_type data_component_type biome damage_type worldgen/biome
    worldgen/structure worldgen/configured_structure_feature worldgen/configured_feature
    worldgen/template_pool world_clock timeline advancement recipe loot_table structure
    instrument test_instance dialog predicate item_modifier custom_stat slot_source
    context_int_provider context_float_provider context_key_set worldgen/feature
    context_int_provider_type context_float_provider_type entity_sub_predicate_type
    environment_attribute enchantment_level_based_value_type map_decoration_type slot_source_type
    potion trim_pattern trim_material banner_pattern jukebox_song consume_effect_type
    cat_variant frog_variant cow_variant chicken_variant pig_variant wolf_variant
    painting_variant wolf_sound_variant villager_type
    cat_sound_variant chicken_sound_variant cow_sound_variant pig_sound_variant
    zombie_nautilus_variant block_entity_type item_sub_predicate_type
    data_component_predicate_type fluid game_event block_sound_set villager_trade
    worldgen/world_preset worldgen/flat_level_generator_preset
    recipe_serializer trigger_type loot_function_type loot_condition_type loot_pool_entry_type
    loot_number_provider_type loot_nbt_provider_type loot_score_provider_type
""".split())
OLD_NAMES = {
    "recipes": "recipe",
    "advancements": "advancement",
    "predicates": "predicate",
    "item_modifiers": "item_modifier",
    "loot_tables": "loot_table",
    "structures": "structure",
    "blocks": "block",
    "items": "item",
    "entity_types": "entity_type",
    "fluids": "fluid",
    "game_events": "game_event",
}
RESOURCE = re.compile(r"data/minecraft/(tags/)?(worldgen/\w+|\w+)/(.+)\.(?:json|nbt)")
WORLDGEN = {
    "biome", "structure", "template_pool", "configured_feature",
    "configured_structure_feature", "feature", "world_preset", "flat_level_generator_preset",
}
PARTICLES_ADDED_IN_1_14 = {
    "campfire_cosy_smoke", "campfire_signal_smoke", "composter", "falling_lava",
    "falling_water", "flash", "landing_lava", "sneeze",
}


def bare(name: str) -> str:
    return name.removeprefix("minecraft:").removeprefix("brigadier:")


def argument(node: dict) -> dict:
    # Newer reports put the parser and its properties under "argument".
    props = node.get("argument", node.get("properties", {}))
    parser = bare(node.get("parser") or props["type"])
    if parser == "entity":
        single = props.get("single_result", props.get("amount") == "single")
        if props.get("players_only", props.get("type") == "players"):
            parser = "player" if single else "players"
        else:
            parser = "entity" if single else "entities"
    elif parser == "score_holder":
        if props.get("multiple", props.get("amount") == "multiple"):
            parser = "score_holders"
    elif parser == "string":
        parser = {"greedy": "greedy_string", "phrase": "quoted_string", "word": "word"}[props["type"]]

    result = {"parser": parser}
    if "registry" in props:
        result["registry"] = bare(props["registry"])
    for key in ("min", "max"):
        if key in props:
            result[key] = props[key]
    return result


class Grammar:
    """Intern identical subtrees across commands and versions."""

    def __init__(self):
        self.branches = []
        self.indexes = {}

    def index(self, children: dict) -> int:
        options = []
        for name, node in sorted(children.items()):
            step = {"name": name}
            if node["type"] == "argument":
                step.update(argument(node))
            if node.get("executable"):
                step["executable"] = True
            if node.get("children"):
                step["children"] = self.index(node["children"])
            if "redirect" in node:
                [step["redirect"]] = node["redirect"]
            elif "children" not in step and "executable" not in step:
                # A redirect to the root has an empty path, so the report leaves it out.
                if name != "run":
                    raise ValueError(f"Unknown empty branch {name!r}")
                step["redirect"] = ""
            options.append(step)

        key = json.dumps(options)
        if key not in self.indexes:
            self.indexes[key] = len(self.branches)
            self.branches.append(options)
        return self.indexes[key]


def client_ids(folder: Path, commands: dict) -> dict[str, set[str]]:
    locations = {}
    if "waypoint" in commands:
        locations["waypoint_style"] = "waypoint_style"
    if "posteffect" in commands:
        locations["post_effect"] = "posteffect"
    if not locations:
        return {}
    result = defaultdict(set)
    with ZipFile(folder / "client.jar") as source:
        for path in source.namelist():
            match = re.fullmatch(r"assets/minecraft/(\w+)/([a-z0-9_./-]+)\.json", path)
            if match and match[1] in locations:
                result[locations[match[1]]].add(match[2])
    return result


def objects(value):
    if isinstance(value, dict):
        yield value
        for child in value.values():
            yield from objects(child)
    elif isinstance(value, list):
        for child in value:
            yield from objects(child)


def pack_formats(source: ZipFile) -> dict[str, tuple[int, int]]:
    try:
        version = json.loads(source.read("version.json"))["pack_version"]
    except KeyError:
        version = json.loads(source.read("pack.mcmeta"))["pack"]["pack_format"]
    if isinstance(version, int):
        return {"data": (version, 0), "resource": (version, 0)}
    if "data" in version:
        return {"data": (version["data"], 0), "resource": (version["resource"], 0)}
    return {
        kind: (version[f"{kind}_major"], version[f"{kind}_minor"])
        for kind in ("data", "resource")
    }


def item_matches(node: dict, names: dict[str, set[str]]):
    if "item_filter" in node:
        names["loot_component_predicate"].update(
            bare(key) for key in node["item_filter"].get("predicates", {})
        )


def loot_types(table: dict, names: dict[str, set[str]], legacy: bool, legacy_predicates: bool):
    if "type" in table:
        names["loot_context"].add(bare(table["type"]))
    for node in objects(table):
        if node.get("type") == "minecraft:dynamic":
            names["loot_dynamic"].add(bare(node["name"]))
        if legacy_predicates and "type_specific" in node:
            names["entity_sub_predicate_type"].add(bare(node["type_specific"]["type"]))
        item_matches(node, names)
        if not legacy:
            continue
        for field in ("condition", "function"):
            if field in node:
                names[f"loot_{field}_type"].add(bare(node[field]))
        for field in ("entries", "children"):
            for entry in node.get(field, []):
                if isinstance(entry, dict) and "type" in entry:
                    names["loot_pool_entry_type"].add(bare(entry["type"]))


def registries(folder: Path, reports: Path, criteria: dict[str, list[str]], formats: dict) -> dict[str, set[str]]:
    names = defaultdict(set)
    has_registries = (reports / "registries.json").exists()
    if has_registries:
        for key, entry in json.loads((reports / "registries.json").read_bytes()).items():
            if bare(key) in REGISTRIES:
                names[bare(key)].update(map(bare, entry["entries"]))
    else:
        for key in ("item", "block"):
            names[key].update(map(bare, json.loads((reports / f"{key}s.json").read_bytes())))
        names["sound_event"].update(json.loads((folder / "sounds.json").read_bytes()))
        # Minecraft 1.13 didn't have registries.json yet. The potion and fluid IDs stayed the
        # same in 1.14.
        first = folder.parent / "1.14/generated/reports/registries.json"
        report = json.loads(first.read_bytes())
        particles = report["minecraft:particle_type"]["entries"]
        names["particle_type"].update(set(map(bare, particles)) - PARTICLES_ADDED_IN_1_14)
        for kind in ("potion", "fluid"):
            names[kind].update(map(bare, report["minecraft:" + kind]["entries"]))

    for location in ("worldgen/minecraft/worldgen", "minecraft/worldgen"):
        root = reports / location
        if not root.is_dir():
            continue
        for kind in sorted(WORLDGEN):
            part = root / kind
            if part.is_dir():
                names["worldgen/" + kind].update(
                    path.relative_to(part).with_suffix("").as_posix()
                    for path in part.rglob("*.json")
                )

    jar = folder / "versions" / folder.name / f"server-{folder.name}.jar"
    legacy_loot = not names["loot_condition_type"]
    legacy_predicates = not names["entity_sub_predicate_type"]
    with ZipFile(jar if jar.exists() else folder / "server.jar") as source:
        flags = set()
        for path in source.namelist():
            if path.startswith("data/minecraft/datapacks/") and path.endswith("/pack.mcmeta"):
                metadata = json.loads(source.read(path))
                flags.update(metadata.get("features", {}).get("enabled", []))
                continue
            if not (match := RESOURCE.fullmatch(path)):
                continue
            tag, kind, name = match.groups()
            kind = OLD_NAMES.get(kind, kind)
            if kind == "advancement" and not tag:
                entries = json.loads(source.read(path))["criteria"]
                criteria[name] = sorted(entries)
                names["trigger_type"].update(bare(entry["trigger"]) for entry in entries.values())
                if legacy_predicates:
                    for node in objects(entries):
                        if "catType" in node:
                            names["cat_texture"].add(bare(node["catType"]))
                        if "type_specific" in node:
                            names["entity_sub_predicate_type"].add(bare(node["type_specific"]["type"]))
            elif kind in REGISTRIES:
                names[kind].add("#" + name if tag else name)
            if kind == "loot_table" and not tag:
                loot_types(json.loads(source.read(path)), names, legacy_loot, legacy_predicates)
            if kind == "villager_trade" and not tag:
                for node in objects(json.loads(source.read(path))):
                    item_matches(node, names)
            if kind == "trade_set" and not tag:
                sequence = json.loads(source.read(path)).get("random_sequence")
                if sequence:
                    names["sequence"].add(bare(sequence))
            if kind == "recipe" and not tag and not has_registries:
                names["recipe_serializer"].add(bare(json.loads(source.read(path))["type"]))
            if kind == "timeline" and not tag:
                markers = json.loads(source.read(path)).get("time_markers", {})
                names["timemarker"].update(map(bare, markers))

        formats[folder.name] = {**pack_formats(source), "features": sorted(flags)}
        # For some early registries, translation keys are the only place to find the IDs.
        if not names["mob_effect"] or not (names["worldgen/biome"] or names["biome"]):
            keys = json.loads(source.read("assets/minecraft/lang/en_us.json"))
            for key, prefix in [
                ("mob_effect", "effect"),
                ("enchantment", "enchantment"),
                ("entity_type", "entity"),
                ("biome", "biome"),
                ("custom_stat", "stat"),
            ]:
                if names[key] or (key == "biome" and names["worldgen/biome"]):
                    continue
                names[key].update(
                    k.split(".")[-1] for k in keys
                    if k.startswith(prefix + ".minecraft.") and k.count(".") == 2
                )
            names["entity_type"].discard("killer_bunny")
    if "loot_component_predicate" in names:
        names["loot_component_predicate"].difference_update(
            names["item_sub_predicate_type"], names["data_component_predicate_type"]
        )
    return names


def component_shapes(reports: Path) -> dict:
    """Keep the field names and types seen in item defaults, without item values."""
    shapes = defaultdict(dict)
    keys = defaultdict(set)

    def visit(path: str, value):
        shape = shapes[path]
        if isinstance(value, dict):
            shape["compound"] = True
            for name, child in value.items():
                keys[path].add(name)
                visit(f"{path}.{name}", child)
        elif isinstance(value, list):
            shape["list"] = True
            for child in value:
                visit(f"{path}[]", child)
        elif isinstance(value, bool):
            shape["boolean"] = True

    combined = reports / "items.json"
    if combined.exists():
        items = json.loads(combined.read_bytes()).values()
    else:
        files = (reports / "minecraft/components/item").glob("*.json")
        items = (json.loads(path.read_bytes()) for path in sorted(files))
    for item in items:
        components = item.get("components", {})
        if isinstance(components, list):
            components = {entry["type"]: entry["value"] for entry in components}
        for name, value in components.items():
            visit(bare(name), value)
    for path, fields in keys.items():
        shapes[path]["fields"] = sorted(fields)
    return {path: shape for path, shape in shapes.items() if shape}


class Properties:
    """Keep shared property sets once and record only the IDs that changed."""

    def __init__(self, empty):
        self.properties = [empty]
        self.changes = {}
        self._indexes = {json.dumps(empty): 0}
        self._previous = {}

    def export(self):
        return {"properties": self.properties, "changes": self.changes}

    def add(self, version: str, data: dict):
        current = {}
        for name, properties in sorted(data.items()):
            signature = json.dumps(properties, sort_keys=True)
            if signature not in self._indexes:
                self._indexes[signature] = len(self.properties)
                self.properties.append(properties)
            current[bare(name)] = self._indexes[signature]

        updates = defaultdict(list)
        for block in sorted(current.keys() | self._previous.keys()):
            index = current.get(block, 0)
            if index != self._previous.get(block, 0):
                updates[index].append(block)
        if updates:
            self.changes[version] = {key: " ".join(names) for key, names in updates.items()}
        self._previous = current


def generate(root: Path, output: Path, legacy_data: Path | None):
    if legacy_data:
        import legacy_commands

    versions = sorted(
        (p for p in root.iterdir() if p.is_dir() and re.fullmatch(r"\d+\.\d+(?:\.\d+)?", p.name)),
        key=lambda p: tuple(map(int, p.name.split("."))),
    )
    if not versions:
        raise ValueError("No version folders found")
    grammar = Grammar()
    states = Properties({})
    components = Properties({})
    advancements = Properties([])
    formats = {}
    roots = {}
    changes = defaultdict(dict)
    previous = {}
    for folder in versions:
        criteria = {}
        if legacy_data:
            major, minor, *patch = map(int, folder.name.split("."))
            if major != 1 or minor >= 13:
                raise ValueError(f"Unexpected legacy release {folder.name}")
            release = (minor, patch[0] if patch else 0)
            if release < (2, 5):
                continue
            children = legacy_commands.commands(*release)
            current = legacy_commands.registries(folder, legacy_data, *release, criteria)
        else:
            reports = folder / "generated/reports"
            children = json.loads((reports / "commands.json").read_bytes())["children"]
            blocks = json.loads((reports / "blocks.json").read_bytes())
            states.add(folder.name, {
                name: block["properties"] for name, block in blocks.items() if block.get("properties")
            })
            current = registries(folder, reports, criteria, formats)
            current.update(client_ids(folder, children))
            if "data_component_type" in current:
                components.add(folder.name, component_shapes(reports))
        advancements.add(folder.name, criteria)
        roots[folder.name] = grammar.index(children)
        for key in sorted(current.keys() | previous.keys()):
            old, new = previous.get(key, set()), current.get(key, set())
            if old != new:
                delta = {}
                if added := new - old:
                    delta["add"] = " ".join(sorted(added))
                if removed := old - new:
                    delta["remove"] = " ".join(sorted(removed))
                changes[key][folder.name] = delta
        previous = current

    output.mkdir(parents=True, exist_ok=True)
    tree = {"roots": roots, "branches": grammar.branches}
    if legacy_data:
        files = {"legacy": {**tree, "registries": changes, "advancements": advancements.export()}}
    else:
        files = {
            "commands": tree,
            "components": components.export(),
            "pack-formats": formats,
            "registries": changes,
            "blocks": states.export(),
            "advancements": advancements.export(),
        }
    for name, data in files.items():
        text = json.dumps(data, separators=(",", ":"))
        (output / f"{name}.json").write_text(text + "\n", encoding="utf-8", newline="\n")
    print(f"{len(roots)} versions, {len(grammar.branches)} distinct command branches")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("reports", type=Path)
    cli.add_argument("--legacy-data", type=Path, help="Build pre-1.13 data using minecraft-data/data/pc")
    cli.add_argument("--output", type=Path, default=OUTPUT)
    args = cli.parse_args()
    generate(args.reports, args.output, args.legacy_data)
