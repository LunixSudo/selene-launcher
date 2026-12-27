"""Completion patterns for Java servers predating Brigadier."""

import json
import re
from collections import defaultdict
from pathlib import Path
from zipfile import ZipFile

RULES = {
    (4, 2): "doFireTick mobGriefing keepInventory doMobSpawning doMobLoot doTileDrops commandBlockOutput",
    (6, 1): "naturalRegeneration doDaylightCycle",
    (8, 0): "logAdminCommands showDeathMessages randomTickSpeed sendCommandFeedback reducedDebugInfo",
    (8, 1): "doEntityDrops",
    (9, 0): "spectatorsGenerateChunks spawnRadius disableElytraMovementCheck",
    (11, 0): "doWeatherCycle maxEntityCramming",
    (12, 0): "doLimitedCrafting maxCommandChainLength announceAdvancements gameLoopFunction",
}
INTEGER_RULES = {"maxEntityCramming", "spawnRadius", "maxCommandChainLength", "randomTickSpeed"}
SOURCES = "ambient|block|hostile|master|music|neutral|player|record|voice|weather"


def add_pattern(node: dict, parts: list[str]):
    """A colon marks an argument, ? a valid stopping point and ... a nested command."""
    if not parts:
        node["executable"] = True
        return
    token, *rest = parts
    if token == "?":
        node["executable"] = True
        add_pattern(node, rest)
    elif token == "...":
        node["redirect"] = [""]
    else:
        for option in token.split("|"):
            key, _, parser = option.partition(":")
            entry = {"type": "literal"}
            if parser:
                entry = {"type": "argument", "parser": parser}
            child = node.setdefault("children", {}).setdefault(key, entry)
            if child.get("parser") != entry.get("parser"):
                raise ValueError(f"Conflicting parsers for {key}")
            add_pattern(child, rest)


def scoreboard(minor: int, add):
    add("scoreboard objectives list")
    add("scoreboard objectives add name:word criteria:objective_criteria ? displayName:greedy_string")
    add("scoreboard objectives remove objective:objective")
    add("scoreboard objectives setdisplay slot:scoreboard_slot ? objective:objective")
    add("scoreboard players list ? player:score_holder")
    add("scoreboard teams list ? team:team")
    add("scoreboard teams add team:word ? displayName:greedy_string")
    add("scoreboard teams remove|empty team:team")
    add("scoreboard teams join team:team ? players:score_holders")
    add("scoreboard teams leave ? players:score_holders")
    option = "scoreboard teams option team:team "
    add(option + "color value:color")
    add(option + "friendlyfire|seeFriendlyInvisibles value:bool")
    player = "player:score_holders objective:objective"
    nbt = " ? dataTag:nbt" if minor >= 8 else ""
    add(f"scoreboard players add|remove {player} count:integer{nbt}")
    add(f"scoreboard players set {player} score:integer{nbt}")
    if minor < 8:
        add("scoreboard players reset player:score_holder")
        return
    add("scoreboard players reset player:score_holders ? objective:objective")
    add("scoreboard players enable player:score_holders trigger:objective")
    add(f"scoreboard players test {player} min:int_range ? max:int_range")
    add(f"scoreboard players operation {player} operation:operation source:score_holder sourceObjective:objective")
    add(option + "nametagVisibility|deathMessageVisibility always|never|hideForOtherTeams|hideForOwnTeam")
    if minor >= 9:
        add(option + "collisionRule always|never|pushOtherTeams|pushOwnTeam")
        add("scoreboard players tag player:score_holders list")
        add("scoreboard players tag player:score_holders add|remove name:word ? dataTag:nbt")


def world_editing(minor: int, add):
    data = "data:word" if minor >= 11 else "data:integer"
    add("setworldspawn ? pos:block_pos")
    add(f"testforblock pos:block_pos block:block ? {data} ? dataTag:nbt")
    add(f"setblock pos:block_pos block:block ? {data} ? destroy|keep|replace ? dataTag:nbt")
    add("summon entity:entity_summon ? pos:vec3 ? dataTag:nbt")
    if minor < 8:
        return
    add("blockdata pos:block_pos dataTag:nbt")
    add("entitydata target:entities dataTag:nbt")
    add("execute target:entities pos:vec3 ...")
    add("execute target:entities pos:vec3 detect at:block_pos block:block data:word ...")
    area = "begin:block_pos end:block_pos destination:block_pos"
    add(f"testforblocks {area} ? all|masked")
    add(f"clone {area} ? replace|masked ? normal|force|move")
    add(f"clone {area} filtered normal|force|move block:block ? {data}")
    fill = f"fill from:block_pos to:block_pos block:block ? {data} ? "
    add(fill + "destroy|hollow|keep|outline ? dataTag:nbt")
    add(fill + "replace ? filter:block ? filterData:word")
    add("worldborder get")
    add("worldborder center pos:vec2")
    add("worldborder set|add size:double ? seconds:integer")
    add("worldborder damage amount|buffer distance:double")
    add("worldborder warning distance blocks:integer")
    add("worldborder warning time seconds:integer")
    stat = "SuccessCount|AffectedBlocks|AffectedEntities|AffectedItems|QueryResult"
    for target in ("block pos:block_pos", "entity target:entities"):
        add(f"stats {target} clear {stat}")
        add(f"stats {target} set {stat} selector:score_holder objective:objective")
        add(f"replaceitem {target} slot:item_slot item:item ? amount:integer ? data:integer ? dataTag:nbt")


def commands(minor: int, patch: int) -> dict:
    version = minor, patch
    tree = {}

    def add(pattern: str):
        add_pattern(tree, pattern.split())

    add("ban name:player ? reason:greedy_string")
    add("ban-ip address:word ? reason:greedy_string")
    add("banlist ? ips|players")
    add("deop|op player:player")
    add("kick player:player ? reason:greedy_string")
    add("pardon name:word")
    add("pardon-ip address:word")
    add("whitelist on|off|list|reload")
    add("whitelist add|remove player:player")
    add("save-all ? flush" if minor >= 11 else "save-all")
    add("save-on|save-off|stop|list|toggledownfall")
    add("help ? page:integer|command:greedy_string")
    add("say message:greedy_string")
    add("tell player:players message:greedy_string")
    add("me action:greedy_string")
    add("time set|add value:integer")
    traveler = "entities" if minor >= 8 else "players"
    add(f"tp target:{traveler} destination:{traveler}")
    item = "item" if minor >= 7 else "integer"
    if minor == 2:
        add("gamemode player:player mode:integer")
        add("give player:player item:integer ? amount:integer ? data:integer")
        add("xp amount:integer player:player")
    else:
        add("debug start|stop")
        add("defaultgamemode mode:gamemode")
        add("gamemode mode:gamemode ? player:players")
        add("xp amount:word ? player:players")
        add("seed")
        add("time set day|night")
        add("tp destination:vec3" + (" ? rotation:rotation" if minor >= 8 else ""))
        add(f"tp target:{traveler} pos:vec3" + (" ? rotation:rotation" if minor >= 8 else ""))
        if minor < 8:
            add("kill")
        give = f"give player:players item:{item} ? amount:integer ? data:integer"
        add(give + (" ? dataTag:nbt" if minor >= 7 else ""))
    if minor >= 4:
        add("difficulty peaceful|easy|normal|hard")
        add("spawnpoint ? player:players ? pos:block_pos")
        add("weather clear|rain|thunder ? duration:integer")
        clear = f"clear ? player:players ? item:{item} ? data:integer"
        add(clear + (" ? maxCount:integer ? dataTag:nbt" if minor >= 8 else ""))
        for since, names in RULES.items():
            if version < since:
                continue
            for name in names.split():
                value = "integer" if name in INTEGER_RULES else "bool"
                if name == "gameLoopFunction":
                    value = "function"
                add(f"gamerule {name} ? value:{value}")
    if version >= (4, 4):
        enchantment = "item_enchantment" if minor >= 8 else "integer"
        add(f"enchant player:players enchantment:{enchantment} ? level:integer")
    if minor >= 5:
        scoreboard(minor, add)
        add("testfor target:entities ? dataTag:nbt" if minor >= 8 else "testfor player:players")
        effect = "mob_effect" if minor >= 8 else "integer"
        prefix = "effect target:entities " if minor >= 8 else "effect target:players "
        add(prefix + f"effect:{effect} ? seconds:integer ? amplifier:integer"
            + (" ? hideParticles:bool" if minor >= 8 else ""))
        if minor >= 6:
            add(prefix + "clear")
    if minor >= 6:
        add("spreadplayers center:vec2 spreadDistance:double maxRange:double respectTeams:bool targets:entities")
        source = SOURCES + " " if minor >= 9 else ""
        add(f"playsound sound:sound_event {source}player:players ? pos:vec3 ? volume:float ? pitch:float ? minimumVolume:float")
    if version >= (6, 4):
        add("setidletimeout minutes:integer")
    if minor >= 7:
        world_editing(minor, add)
        add("tellraw player:players message:component")
        if minor < 12:
            action = "give|take" if minor >= 8 else "give"
            add(f"achievement {action} stat:achievement|* ? player:players")
    if minor >= 8:
        add("kill ? target:entities")
        add("time query daytime|gametime" + ("|day" if minor >= 9 else ""))
        add("title player:players clear|reset")
        add("title player:players times fadeIn:integer stay:integer fadeOut:integer")
        title = "title|subtitle|actionbar" if minor >= 11 else "title|subtitle"
        add(f"title player:players {title} title:component")
        add("trigger objective:objective add|set value:integer")
        add("particle name:particle pos:vec3 delta:vec3 speed:float ? count:integer ? force|normal"
            + (" ? player:players ? params:greedy_string" if minor >= 9 else ""))
    if version >= (9, 3):
        add(f"stopsound player:players ? {SOURCES} ? sound:sound_event")
    if minor >= 10:
        add("teleport target:entities pos:vec3 ? rotation:rotation")
    if minor >= 11:
        add("locate EndCity|Fortress|Mansion|Mineshaft|Monument|Stronghold|Temple|Village")
    if minor >= 12:
        add("reload")
        add("function name:function ? if|unless selector:entities")
        add("recipe give|take player:players recipe:recipe|*")
        add("advancement grant|revoke player:players everything")
        add("advancement grant|revoke player:players only advancement:advancement ? criterion:word")
        add("advancement grant|revoke player:players through|from|until advancement:advancement")
        add("advancement test player:players advancement:advancement ? criterion:word")

    roots = tree["children"]
    for alias, name in {"?": "help", "msg": "tell", "w": "tell"}.items():
        roots[alias] = roots[name]
    return roots


def registries(
    folder: Path, data: Path, minor: int, patch: int, criteria: dict[str, list[str]]
) -> dict[str, set[str]]:
    ids = defaultdict(set)
    if minor < 7:
        return ids

    def names(kind: str) -> set[str]:
        entries = json.loads((data / f"1.{minor}" / f"{kind}.json").read_bytes())
        return {row["name"] for row in entries if re.fullmatch(r"[a-zA-Z0-9_]+", row["name"])}

    ids["item"] = names("items")
    ids["block"] = names("blocks")
    ids["entity_type"] = names("entities") - {"Mob", "Monster"}
    if minor >= 8:
        ids["particle_type"] = names("particles")
        ids["enchantment"] = names("enchantments")
        ids["mob_effect"] = {re.sub(r"(?<!^)([A-Z])", r"_\1", name).lower() for name in names("effects")}
    if minor >= 9:
        ids["potion"].update("""
            empty water mundane thick awkward luck
            night_vision long_night_vision invisibility long_invisibility
            leaping long_leaping strong_leaping fire_resistance long_fire_resistance
            swiftness long_swiftness strong_swiftness slowness long_slowness
            water_breathing long_water_breathing healing strong_healing harming strong_harming
            poison long_poison strong_poison regeneration long_regeneration strong_regeneration
            strength long_strength strong_strength weakness long_weakness
        """.split())

    # Some releases use different network data and command IDs.
    if minor == 7:
        ids["block"].difference_update({"large_flowers", "wood_planks"})
        ids["block"].update({"double_plant", "planks"})
    if minor < 11:
        ids["entity_type"].update("""
            LightningBolt XPOrb Painting ThrownEgg LeashKnot FireworksRocketEntity
            MinecartChest MinecartCommandBlock MinecartFurnace MinecartHopper MinecartSpawner MinecartTNT
        """.split())
        if minor >= 9:
            ids["entity_type"].update({"AreaEffectCloud", "DragonFireball", "ShulkerBullet", "SpectralArrow"})
        if minor == 10:
            ids["entity_type"].add("PolarBear")
            ids["block"].update({"bone_block", "magma", "nether_wart_block", "red_nether_brick", "structure_void"})
    else:
        ids["entity_type"].add("lightning_bolt")
        ids["block"] = {name.replace("light_gray_", "silver_") for name in ids["block"]}
        if minor == 11:
            ids["enchantment"].discard("sweeping_edge")
            if patch >= 1:
                ids["enchantment"].add("sweeping")
                ids["item"].add("iron_nugget")

    sounds = folder / "sounds.json" if minor >= 8 else folder.parent / "1.7.10/sounds.json"
    ids["sound_event"].update(json.loads(sounds.read_bytes()))
    with ZipFile(folder / "client.jar") as source:
        if minor == 12:
            for path in source.namelist():
                match = re.fullmatch(r"assets/minecraft/(advancement|recipe)s/(.+)\.json", path)
                if match and match[1] == "advancement":
                    criteria[match[2]] = sorted(json.loads(source.read(path))["criteria"])
                elif match:
                    ids["recipe"].add(match[2])
        else:
            lang = next(name for name in source.namelist() if name.lower().endswith("/en_us.lang"))
            lines = source.read(lang).decode("utf-8-sig").splitlines()
            for line in lines:
                key = line.partition("=")[0]
                if key.startswith("achievement.") and key.endswith(".desc"):
                    ids["achievement"].add(key.removesuffix(".desc"))
                if key.startswith("stat.") and key.count(".") == 1 and "%s" not in line:
                    ids["achievement"].add(key)
    return ids
