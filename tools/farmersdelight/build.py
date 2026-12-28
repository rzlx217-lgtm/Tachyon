"""Build the Tachyon content package from the player's Farmer's Delight 1.3.4 JAR.

Only resources are read. Recipe and food data (c) 2020 vectorwing, MIT.
Run with --update-recipes when intentionally rebuilding the Rust recipe index.
"""
import argparse
import hashlib
from itertools import product
import json
from pathlib import Path
import zipfile

from signs import convert_sign

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
INDEX = ROOT / "crates/mod-farmers-delight/src/recipes.json"
SHA = "139ad7696462c89c03eea463f805abffa552526c5dadaadae221dd9624cb197c"
FD = "farmersdelight:"
MC = "minecraft:"
ASSETS = "assets/farmersdelight/"
DATA = "data/farmersdelight/"
ITEMS = json.loads((HERE / "items.json").read_text())
SEEDS = {"onions": "onion", "cabbages": "cabbage_seeds", "rice": "rice",
         "budding_tomatoes": "tomato_seeds"}
MANIFEST = """id = "farmersdelight"
name = "Farmer's Delight"
version = "1.3.4"
authors = ["vectorwing"]
api = "0.2"
side = "both"
capabilities = ["registries"]
"""
# NeoForge provides these convention tags, but a stand-alone Tachyon world may not.
BASE = {
    "eggs": ["egg", "brown_egg", "blue_egg"], "bones": ["bone"],
    "mushrooms": ["brown_mushroom", "red_mushroom"], "drinks/milk": ["milk_bucket"],
    "foods/berry": ["sweet_berries", "glow_berries"], "foods/bread": ["bread"],
    "foods/vegetable": ["carrot", "potato", "beetroot"],
    "buckets/water": ["water_bucket"], "ingots/iron": ["iron_ingot"],
    "tools/shear": ["shears"],
    **{"crops/"+v: [v] for v in ("wheat", "carrot", "potato", "beetroot")},
}
for color in "white orange magenta light_blue yellow lime pink gray light_gray cyan purple blue brown green red black".split():
    BASE["dyes/"+color] = [color+"_dye"]


def read(jar, name):
    return json.loads(jar.read(name))


def tag_values(jar):
    tags = {"c:"+key: [MC+v for v in vs] for key, vs in BASE.items()}
    for path in jar.namelist():
        if path.startswith(("data/c/tags/item/", DATA+"tags/item/")) and path.endswith(".json"):
            key = path.split("/")[1]+":"+path.split("/tags/item/")[1][:-5]
            tags.setdefault(key, []).extend(read(jar, path)["values"])
    return tags


def choices(ing, tags):
    if isinstance(ing, list):
        return sorted(set().union(*(choices(i, tags) for i in ing)))
    if "item" in ing:
        return [ing["item"]]
    if "tag" in ing:
        entries = tags[ing["tag"]]
        return choices([{"tag": x[1:]} if x.startswith("#") else {"item": x}
                        for x in entries if isinstance(x, str)], tags)
    if ing["type"] == "neoforge:difference":
        return sorted(set(choices(ing["base"], tags)) - set(choices(ing["subtracted"], tags)))
    return choices(ing["children"], tags)


def compile_kitchen(recipe, tags, cuts, meals):
    inputs = [choices(i, tags) for i in recipe["ingredients"]]
    assert all(inputs)
    if recipe["type"] == FD+"cutting":
        tool = recipe["tool"]
        action = (tool[0] if isinstance(tool, list) else tool)["action"].split("_")[0]
        outputs = [[i["item"], 1, 1.0] if isinstance(i["item"], str) else
                   [i["item"]["id"], i["item"].get("count", 1), i.get("chance", 1.0)]
                   for i in recipe["result"]]
        assert len(inputs) == 1
        cuts.append([inputs[0], action, outputs, recipe["sound"] if isinstance(recipe.get("sound"), str) else recipe.get("sound", {}).get("sound_id")])
    else:
        out = recipe["result"]
        info = ITEMS.get(out["id"].removeprefix(FD), {})
        container = recipe.get("container", {}).get("id")
        if not container and "container" in info:
            container = MC+info["container"]
        meals.append([inputs, out["id"], out["count"], recipe.get("cookingtime", 200),
                      container, recipe.get("experience", 0)])


def ingredient(value):
    if isinstance(value, list):
        return [ingredient(v) for v in value]
    return value["item"] if "item" in value else "#"+value["tag"]


def convert_recipe(r):
    r.pop("neoforge:conditions", None)
    if "key" in r:
        r["key"] = {k: ingredient(v) for k, v in r["key"].items()}
    if "ingredients" in r:
        r["ingredients"] = [ingredient(v) for v in r["ingredients"]]
    for k in ("ingredient", "addition", "base", "template"):
        if k in r:
            r[k] = ingredient(r[k])
    return r


def declare_item(name, info):
    components = {}
    item = dict(template=MC+"stick", components=components)
    if "stack" in info:
        item["max_stack_size"] = info["stack"]
    if "container" in info:
        item["crafting_remainder"] = MC+info["container"]
        components[MC+"use_remainder"] = dict(id=MC+info["container"], count=1)
    for crop, seed in SEEDS.items():
        if name == seed:
            item["block"] = FD+crop
    if name.endswith("_knife"):
        material = name.split("_")[0]
        item["template"] = MC+("stone" if material == "flint" else material)+"_sword"
        # DiggerItem uses one point per block. A sword template alone would
        # wear twice as fast and apply cobweb speeds to the wrong blocks.
        speed = {"flint": 4, "iron": 6, "golden": 12, "diamond": 8, "netherite": 9}
        components[MC+"tool"] = dict(rules=[dict(blocks="#"+FD+"mineable/knife",
                                                  speed=speed[material], correct_for_drops=True)],
                                     damage_per_block=1, can_destroy_blocks_in_creative=False)
        components[MC+"weapon"] = dict(item_damage_per_attack=1)
        # KnifeItem.createAttributes uses the tier's bonus +0.5 and speed -2.
        damage = {"flint": 1.5, "iron": 2.5, "golden": 0.5, "diamond": 3.5, "netherite": 4.5}
        components[MC+"attribute_modifiers"] = [
            dict(type=MC+"attack_"+attr, id=MC+"base_attack_"+attr, amount=n,
                 operation="add_value", slot="mainhand")
            for attr, n in (("damage", damage[material]), ("speed", -2.0))]
    if "nutrition" in info or info.get("drink"):
        components[MC+"food"] = dict(nutrition=info.get("nutrition", 0),
                                     saturation=info.get("saturation", 0),
                                     can_always_eat=info.get("always", False) or info.get("drink", False))
        consume = dict(consume_seconds=info.get("duration", 1.6))
        if info.get("drink"):
            consume.update(animation="drink", sound=MC+"entity.generic.drink", has_consume_particles=False)
        if "effect" in info:
            effect, duration, chance = info["effect"]
            entry = dict(id=effect, duration=duration)
            if effect.startswith(FD) or effect == MC+"speed":
                entry["show_particles"] = False
            consume["on_consume_effects"] = [dict(type=MC+"apply_effects", effects=[entry], probability=chance)]
        components[MC+"consumable"] = consume
    return item


def box(*coords):
    return [n/16 for n in coords]


def rotated(boxes, turns):
    for _ in range(turns):
        boxes = [(16-z1, y, x, 16-z, y1, x1) for x, y, z, x1, y1, z1 in boxes]
    return [box(*b) for b in boxes]


def food_shapes(name):
    """Match the plate, remaining servings and rotation instead of a full-block hitbox."""
    directions = ["north", "east", "south", "west"]
    if name == "gleaming_salad_block":
        # The bowl stays the same size, even when empty.
        return {"default": [box(3, 0, 3, 13, 2, 13), box(2, 2, 2, 14, 6, 14)]}
    if name == "rice_roll_medley_block":
        # RiceRollMedleyBlock uses SHAPE_EAST_WEST when facing north or south.
        base = [(1, 1, 2, 15, 3, 14), (3, 0, 2, 5, 2, 14), (11, 0, 2, 13, 2, 14)]
        return dict(property="facing", values={d: rotated(base, i) for i, d in enumerate(directions)})
    key = "servings"
    tray = [(1, 0, 1, 15, 1, 15), (1, 1, 1, 15, 2, 2), (1, 1, 14, 15, 2, 15),
            (1, 1, 2, 2, 2, 14), (14, 1, 2, 15, 2, 14)]
    if name.endswith("_pie") or name == "sweet_berry_cheesecake":
        key = "bites"
        tray = []
        dishes = [[(2, 0, 2, 14, 4, 14)], [(2, 0, 8, 8, 4, 14), (2, 0, 2, 14, 4, 8)],
                  [(2, 0, 2, 14, 4, 8)], [(8, 0, 2, 14, 4, 8)]]
    elif name == "roast_chicken_block":
        dishes = [[]] + [[(4, 1, z, 12, 8, 12)] for z in (10, 8, 6, 4)]
    elif name == "honey_glazed_ham_block":
        dishes = [[], [(4, 1, 3, 12, 3, 11)], [(4, 1, 6, 12, 9, 10)],
                  [(4, 2, 4, 12, 10, 10)], [(4, 2, 2, 12, 10, 10)]]
    elif name == "shepherds_pie_block":
        dishes = [[], [(2, 1, 8, 8, 8, 14)], [(2, 1, 8, 14, 8, 14)],
                  [(8, 1, 2, 14, 8, 8), (2, 1, 8, 14, 8, 14)], [(2, 1, 2, 14, 8, 14)]]
    else:
        return dict(property=key, values={str(n): [box(2, 0, 2, 14, max(2, n*2), 14)] for n in range(5)})
    return dict(properties=[key, "facing"], values={
        f"{n},{d}": rotated(tray+parts, i)
        for n, parts in enumerate(dishes) for i, d in enumerate(directions)})


def rope_shapes(height):
    # RopeBlock inherits the outline from IronBarsBlock. RopeFenceBlock uses
    # the same two-pixel post and arms, but its collision extends above them.
    values = {}
    for north, east, south, west in product((False, True), repeat=4):
        key = ",".join(str(v).lower() for v in (north, east, south, west))
        parts = [box(7, 0, 0 if north else 7, 9, height, 16 if south else 9)]
        if west:
            parts.append(box(0, 0, 7, 7, height, 9))
        if east:
            parts.append(box(9, 0, 7, 16, height, 9))
        values[key] = parts
    return dict(properties=["north", "east", "south", "west"], values=values)


def rope_gate_shapes():
    # Even an open or wall-mounted gate keeps its full selection outline.
    outline = {}
    collision = {}
    for i, face in enumerate(("north", "east", "south", "west")):
        outline[face] = rotated([(0, 0, 7, 16, 14, 9)], i)
        collision[face+",false"] = rotated([(0, 0, 7, 16, 24, 9)], i)
    return (dict(property="facing", values=outline),
            dict(properties=["facing", "open"], values=collision, default=[]))


def basket_shapes():
    # A cube minus a 12 x 12 x 14 opening. Each face except the mouth
    # has a two-pixel wall. Overlap at the corners is part of the union.
    walls = {
        "down": box(0, 0, 0, 16, 2, 16), "up": box(0, 14, 0, 16, 16, 16),
        "north": box(0, 0, 0, 16, 16, 2), "south": box(0, 0, 14, 16, 16, 16),
        "west": box(0, 0, 0, 2, 16, 16), "east": box(14, 0, 0, 16, 16, 16),
    }
    return dict(property="facing", values={
        face: [wall for side, wall in walls.items() if side != face] for face in walls})


def declare_block(name, state):
    auto = name in ITEMS and name != "rice"
    block = dict(item=auto)
    template = "oak_planks"
    inherit = set()
    props = {}
    if auto and "stack" in ITEMS[name]:
        block["components"] = {MC+"max_stack_size": ITEMS[name]["stack"]}
    if name == "skillet":
        components = block.setdefault("components", {})
        components[MC+"max_damage"] = 250
        components[MC+"damage"] = 0
        components[MC+"enchantable"] = dict(value=14)
        components[MC+"tool"] = dict(rules=[], damage_per_block=1)
        components[MC+"weapon"] = dict(item_damage_per_attack=1)
        components[MC+"attribute_modifiers"] = [
            dict(type=MC+"attack_"+attr, id=ns+"base_attack_"+attr, amount=n,
                 operation="add_value", slot="mainhand")
            for attr, n, ns in (("damage", 7.0, MC), ("speed", -3.1, MC), ("knockback", 1.0, FD))]
    if name in ("rice", "rice_panicles"):
        template = "seagrass" if name == "rice" else "glass"
        if name == "rice":
            block["block_item"] = FD+"rice"
        else:
            block["pick_item"] = FD+"rice"
        block["properties"] = dict(random_ticks=True, occludes=False, hardness=0, sounds=MC+"wheat")
        block["shapes"] = dict(property="age", values={
            str(i): [box(m, 0, m, 16-m, h, 16-m)] for i, (m, h) in
            enumerate([(3, 8), (3, 10), (2, 12), (1, 16)])})
        block["collision_shapes"] = {"default": []}
    elif name == "rice_bale":
        # RiceBaleBlock copies hay's properties, but only has FACING. A hay
        # template adds AXIS and triples its states. Kelp has the same hardness
        # and sound without AXIS. The runtime supplies fallOn and fire odds.
        template = "dried_kelp_block"
        block["properties"] = dict(explosion_resistance=0.5, map_color=18)
        block.setdefault("components", {})["!"+MC+"cooking_fuel"] = {}
    elif name in SEEDS:
        template = "wheat"
        inherit.add("age")
        block["block_item"] = FD+SEEDS[name]
    elif name.endswith("sign"):
        wall = "wall_" in name
        hanging = "hanging" in name
        template = "oak_"+("wall_" if wall else "")+("hanging_" if hanging else "")+"sign"
        color = name.split("canvas")[0].replace("wall_", "").replace("hanging_", "").strip("_")
        block["wood_type"] = FD+"canvas"+("_"+color if color else "")
        if not wall:
            block["wall_block"] = FD+name.replace("canvas_sign", "canvas_wall_sign") if not hanging else FD+name.replace("hanging_", "wall_hanging_")
    elif name.endswith("_crate") or name == "rice_bag":
        # The storage blocks copy block properties, not the template item's fuel.
        if name == "rice_bag":
            template = "white_wool"
        else:
            block["properties"] = dict(explosion_resistance=3.0)
        block.setdefault("components", {})["!"+MC+"cooking_fuel"] = {}
    elif name.endswith("_basket"):
        # Shulker supplies the 27-slot factory and six-way facing. Keep the
        # basket's own enabled and waterlogged state, without a barrel open state.
        template = "shulker_box"
        inherit.add("facing")
        props["enabled"] = ["true", "false"]
        props["waterlogged"] = ["false", "true"]
        block["shapes"] = block["collision_shapes"] = basket_shapes()
        block["interaction_shapes"] = {"default": [box(0, 0, 0, 16, 16, 16)]}
        wood = "bamboo" if name == "bamboo_basket" else "oak"
        block["properties"] = dict(hardness=1.5, explosion_resistance=1.5,
                                   requires_tool=False, map_color=0, sounds=MC+wood+"_planks")
    elif name.endswith("_cabinet"):
        template = "barrel"
        inherit.update(["facing", "open"])
        wood = name.rsplit("_", 1)[0]
        if wood in ("cherry", "bamboo", "crimson", "warped"):
            block["properties"] = dict(sounds=MC+wood+"_planks")
        for side in ("up", "down"):
            for v in ("true", "false"):
                state["variants"][f"facing={side},open={v}"] = state["variants"][f"facing=north,open={v}"]
    elif name in ("wild_cabbages", "wild_beetroots", "wild_tomatoes", "sandy_shrub"):
        # SimpleBlockFeature checks the template's survival rule after the
        # placement filters. Dandelions reject even a matching sand patch.
        template = "dead_bush"
    elif name.endswith("_colony"):
        # Inherit mycelium support, then add the four ages from the variants.
        template = name.removesuffix("_colony")
        block["pick_item"] = MC+template
        block["properties"] = dict(random_ticks=True)
        block["shapes"] = dict(property="age", values={
            str(age): [box(4-age, 0, 4-age, 12+age, 8+age*2, 12+age)] for age in range(4)})
        block["collision_shapes"] = {"default": []}
    elif name.startswith("wild_"):
        template = "tall_grass" if name == "wild_rice" else "dandelion"
        inherit.add("half")
        if name == "wild_rice":
            props["waterlogged"] = ["false", "true"]
    elif name in ("tomatoes", "tomatoes_on_rope"):
        template = "beetroots"
        block["pick_item"] = FD+"tomato_seeds"
        inherit.add("age")
        block["properties"] = dict(random_ticks=True)
        if name == "tomatoes_on_rope":
            props["rope_source"] = ["farmersdelight", "quark", "supplementaries"]
    elif name == "rich_soil_farmland":
        template = "farmland"
        block["properties"] = dict(random_ticks=True)
        block["base_block"] = FD+"rich_soil"
        inherit.add("moisture")
    elif name in ("rich_soil", "organic_compost"):
        template = "dirt"
        block["properties"] = dict(random_ticks=True)
    elif name == "stove":
        template = "bricks"
        block["state_light"] = dict(properties=["lit"], values={"true": 13}, default=0)
    elif name == "gleaming_salad_block":
        block["state_light"] = dict(
            properties=["servings"],
            values={str(servings): servings * 3 for servings in range(1, 5)},
            default=0,
        )
    elif name == "tatami":
        template = "white_wool"
    elif name == "straw_bale":
        template = "hay_block"
        inherit.add("axis")
    elif name in ("rope_fence", "rope_fence_gate"):
        template = name.replace("rope_", "oak_")
        inherit.update(["facing", "open", "in_wall"])
        block["properties"] = dict(hardness=1.0, explosion_resistance=1.0)
        if name == "rope_fence":
            block["shapes"] = rope_shapes(16)
            block["collision_shapes"] = rope_shapes(24)
        else:
            block["shapes"], block["collision_shapes"] = rope_gate_shapes()
            block["open_sound"] = FD+"block.rope_fence_gate.open"
            block["close_sound"] = FD+"block.rope_fence_gate.close"
    elif name == "rope":
        # RopeBlock extends IronBarsBlock. The neighbours use that class for
        # their own half of the connection, even when the rope is placed last.
        template = "iron_bars"
        inherit.update(["north", "east", "south", "west", "waterlogged"])
        props["tied_to_bell"] = ["false", "true"]
        block["properties"] = dict(occludes=False, hardness=0.2, explosion_resistance=0.2,
                                   requires_tool=False, sounds=MC+"brown_carpet")
        block["shapes"] = rope_shapes(16)
        block["collision_shapes"] = {"default": []}
    elif name == "canvas_rug":
        template = "white_carpet"
        block["properties"] = dict(hardness=0.2, explosion_resistance=0.2, sounds=MC+"grass_block")
    elif name in ("full_tatami_mat", "half_tatami_mat"):
        # Surface support and wool sounds come from carpet. ModBlocks gives
        # both mats the same strength, but only the half mat breaks on push.
        template = "white_carpet"
        block["properties"] = dict(hardness=0.3, explosion_resistance=0.3,
                                   push_reaction="POPPED" if name == "half_tatami_mat" else "PUSH_PULL")
        mat_shape = {"default": [box(0, 0, 0, 16, 2, 16)]}
        block["shapes"] = block["collision_shapes"] = mat_shape
    boxes = {"cutting_board": (1, 0, 1, 15, 1, 15), "cooking_pot": (2, 0, 2, 14, 10, 14),
             "skillet": (1, 0, 1, 15, 4, 15),
             "safety_net": (0, 7, 0, 16, 9, 16)}
    food = name.endswith(("_block", "_pie")) or name == "sweet_berry_cheesecake"
    if food or name in boxes:
        template = "glass"
        block["properties"] = dict(occludes=False, hardness=0.5,
                                   sounds=MC+("lantern" if name in ("cooking_pot", "skillet") else "oak_planks"))
        shape = food_shapes(name) if food else {"default": [box(*boxes[name])]}
        block["shapes"] = block["collision_shapes"] = shape
        if name in ("skillet", "cooking_pot"):
            support = "true" if name == "skillet" else "tray"
            block["collision_shapes"] = dict(property="support", default=shape["default"],
                                   values={support: shape["default"] + [box(0, -1, 0, 16, 0, 16)]})
    if name in boxes:
        # Inherit SimpleWaterloggedBlock for buckets and water ticks without
        # adding the chain axis or replacing the custom shapes above.
        template = "waxed_copper_grate"
        inherit.add("waterlogged")
    if name == "safety_net":
        # Keep SimpleWaterloggedBlock for bucket pickup and refill. The runtime
        # handles SafetyNetBlock's landing separately from the grate template.
        block["properties"].update(hardness=0.2, sounds=MC+"brown_carpet")
    for key in state.get("variants", {}):
        for pair in filter(bool, key.split(",")):
            k, v = pair.split("=")
            if k not in inherit and v not in props.setdefault(k, []):
                props[k].append(v)
    block["template"] = MC+template
    if props:
        facing = {"rice_bale": "up", "tatami": "down"}.get(name, "north")
        defaults = {"facing": facing, "support": "none", "part": "foot"}
        block["state_properties"] = {}
        block["default_state"] = {}
        for k, vs in props.items():
            boolean = set(vs) == {"true", "false"}
            block["state_properties"][k] = dict(type="boolean") if boolean else dict(type="enum", values=vs)
            block["default_state"][k] = ("false" if boolean else
                                         max(vs) if k == "servings" else defaults.get(k, vs[0]))
    if "waterlogged" in inherit:
        block.setdefault("default_state", {})["waterlogged"] = "false"
    if name.endswith("_basket"):
        block["default_state"].update(facing="up", enabled="true")
    return block


def loot(v):
    """Convert legacy 1.21 tables to the 26.3 predicate and modifier codecs."""
    if isinstance(v, list):
        return [loot(child) for child in v]
    if not isinstance(v, dict):
        return v
    c = v.get("condition")
    if c == "neoforge:can_item_perform_ability":
        return MC+"tool/can_shear"
    if c == MC+"block_state_property":
        return dict(type=MC+"match_block", blocks=v["block"], state=v["properties"])
    out = {}
    for key, val in v.items():
        if key == "conditions":
            conditions = loot(val)
            out["condition"] = conditions[0] if len(conditions) == 1 else dict(type=MC+"all_of", terms=conditions)
        elif key == "functions":
            mods = [loot(f) for f in val if f["function"] not in (FD+"copy_skillet", MC+"copy_components")]
            if mods:
                out["modifier"] = mods
        elif key in ("function", "condition"):
            out["type"] = val
        elif key in ("rolls", "bonus_rolls") and isinstance(val, float):
            out[key] = int(val)
        else:
            out[key] = loot(val)
    return out


def simple_drop(name, count=1, when=None):
    entry = dict(type=MC+"item", name=FD+name)
    if count != 1:
        entry["modifier"] = dict(type=MC+"set_count", count=count)
    pool = dict(rolls=1, entries=[entry])
    if when:
        pool["condition"] = dict(type=MC+"match_block", blocks=FD+when, state={"age": "7"})
    return pool


def crops(jar, files):
    # Wheat's native growth and bone meal have eight states. Map those onto
    # the two stages of tomato growth. Rice uses separate lower and upper blocks.
    def variants(name):
        return files[ASSETS+"blockstates/"+name+".json"]["variants"]
    tomato = variants("budding_tomatoes")
    for age in range(4):
        tomato[f"age={age+4}"] = variants("tomatoes")[f"age={age},ropelogged=false"]
    files[DATA+"loot_table/blocks/budding_tomatoes.json"] = dict(
        type=MC+"block", pools=[simple_drop("tomato_seeds"), simple_drop("tomato", 2, "budding_tomatoes")])
    # Resolve the NeoForge temperature filters against Tachyon's overworld
    # biomes at conversion time. Keep the same origin for all layers of a patch.
    temperate = ("beach birch_forest cherry_grove cold_ocean dappled_forest dark_forest "
                 "deep_cold_ocean deep_dark deep_frozen_ocean deep_lukewarm_ocean deep_ocean "
                 "dripstone_caves flower_forest forest lukewarm_ocean mangrove_swamp meadow "
                 "ocean old_growth_birch_forest pale_garden plains river sulfur_caves "
                 "sunflower_plains swamp warm_ocean")
    regions = {
        "wild_cabbages": "beach snowy_beach", "wild_beetroots": "beach snowy_beach",
        "wild_onions": temperate, "wild_carrots": temperate,
        "wild_tomatoes": "savanna savanna_plateau windswept_savanna desert badlands wooded_badlands eroded_badlands",
        "wild_rice": "swamp mangrove_swamp jungle sparse_jungle bamboo_jungle",
        "wild_potatoes": "taiga old_growth_pine_taiga old_growth_spruce_taiga stony_shore windswept_forest windswept_gravelly_hills windswept_hills",
        "brown_mushroom_colony": "mushroom_fields", "red_mushroom_colony": "mushroom_fields",
    }

    def spread(radius):
        return dict(type=MC+"trapezoid", min=-radius, max=radius, plateau=0)

    def patch(config, radius, feature, filters):
        return dict(feature=feature, placement=[
            dict(type=MC+"count", count=config["tries"]),
            dict(type=MC+"offset", x=spread(radius), y=spread(config["y_spread"]), z=spread(radius)),
            *filters])

    def simple(state):
        return dict(type=MC+"simple_block", to_place=state)

    for name, regions_list in regions.items():
        path = "patch_"+name
        config = read(jar, DATA+"worldgen/configured_feature/"+path+".json")["config"]
        original = read(jar, DATA+"worldgen/placed_feature/"+path+".json")
        placement = [v for v in original["placement"] if v["type"].startswith(MC)]
        layers = []
        if name == "wild_rice":
            for step in placement:
                if step["type"] == MC+"heightmap":
                    step["heightmap"] = "OCEAN_FLOOR_WG"
            checks = [dict(type=MC+"matching_blocks", blocks=MC+"water"),
                      dict(type=MC+"matching_blocks", blocks=MC+"air", offset=[0, 1, 0]),
                      dict(type=MC+"matching_block_tag", tag=FD+"terrain", offset=[0, -1, 0])]
            # The template describes the halves, but vanilla's double-plant
            # placement table only knows vanilla IDs. Place both together.
            halves = [dict(feature=simple(dict(id=FD+name, properties=dict(half=half, waterlogged=water))),
                           placement=steps) for half, water, steps in [
                               ("lower", "true", []), ("upper", "false", [dict(type=MC+"offset", x=0, y=1, z=0)])]]
            layers.append(patch(config, config["xz_spread"], dict(type=MC+"sequence", features=halves),
                                [dict(type=MC+"block_predicate_filter", predicate=dict(type=MC+"all_of", predicates=checks))]))
        for key in ("floor_feature", "primary_feature", "secondary_feature"):
            if key not in config:
                continue
            source = config[key]
            provider = source["feature"]["config"]["to_place"]
            if provider["type"] == MC+"randomized_int_state_provider":
                state = dict(type=MC+"weighted", entries=[
                    dict(weight=1, data=dict(id=FD+name, properties=dict(age=str(i)))) for i in range(4)])
            else:
                state = dict(id=provider["state"]["Name"])
            radius = config["xz_spread"] - (2 if key == "primary_feature" else 0)
            layers.append(patch(config, radius, simple(state), source["placement"]))
        files[DATA+"worldgen/feature/"+path+".json"] = dict(type=MC+"overlay", features=layers)
        files[DATA+"worldgen/placed_feature/"+path+".json"] = dict(feature=FD+path, placement=placement)
        files[DATA+"neoforge/biome_modifier/"+name+".json"] = dict(
            type="neoforge:add_features", biomes=[MC+b for b in regions_list.split()],
            features=FD+path, step="vegetal_decoration")


def trades(files):
    """VillagerEvents' default listings join the existing pools before selection."""
    def offer(group, key, wants, gives, uses, xp):
        path = group.split("/")[0]+"/"+key
        files[DATA+"villager_trade/"+path+".json"] = dict(
            wants=wants, gives=gives, max_uses=uses, xp=xp, reputation_discount=0.05)
        tag = "data/minecraft/tags/villager_trade/"+group+".json"
        files.setdefault(tag, dict(values=[]))["values"].append(FD+path)

    emerald = dict(id=MC+"emerald")
    for name, count, level in [("onion", 26, 1), ("tomato", 26, 1), ("cabbage", 16, 2), ("rice", 20, 2)]:
        offer(f"farmer/level_{level}", name+"_emerald", dict(id=FD+name, count=count),
              emerald, 16, 2 if level == 1 else 5)
    for name in ("cabbage_seeds", "tomato_seeds", "rice", "onion"):
        offer("wandering_trader/common", "emerald_"+name, emerald, dict(id=FD+name), 1, 12)


def bonus_loot(jar, files):
    """Compile release modifiers without replacing vanilla or other data packs' tables."""
    entries = read(jar, "data/neoforge/loot_modifiers/global_loot_modifiers.json")["entries"]
    chests, blocks, pools = {}, {}, []
    for key in entries:
        name = key.removeprefix(FD)
        rule = read(jar, DATA+"loot_modifiers/"+name+".json")
        conditions = rule["conditions"]
        if rule["type"] == FD+"add_loot_table":
            source = conditions[0]["loot_table_id"]
            path = DATA+"loot_table/"+rule["table"].removeprefix(FD)+".json"
            files[path] = loot(read(jar, path))
            chests[source] = rule["table"]
        elif name.startswith(("slicing_", "straw_")) or name == "scavenging_pumpkin":
            # These twelve rules use block state (including the number of bites).
            # All target the knife tag or its alias, straw_harvesters.
            block = next(c for c in conditions if "block" in c or "terms" in c)
            chance = next((c["chance"] for c in conditions if "chance" in c), 1)
            for target in block.get("terms", [block]):
                output = rule.get("slice") or rule.get("added_item") or rule["item"]
                count = rule.get("count", 7 if target["block"] == MC+"cake" else 4 if "slice" in rule else 1)
                blocks[target["block"]] = [output, count, chance, target.get("properties", {}).get("age"),
                                            "slice" in rule, rule.get("removed_item")]
        else:
            assert rule["type"] == FD+"add_item" and rule.get("count", 1) == 1
            for condition in conditions:
                for term in condition.get("terms", [condition]):
                    if term["condition"] == MC+"entity_properties":
                        term["predicate"] = {MC+("entity_type" if k == "type" else k): v
                                             for k, v in term["predicate"].items()}
            pools.append(loot(dict(rolls=1, conditions=conditions,
                                  entries=[dict(type=MC+"item", name=rule["item"])])))
    assert (len(entries), len(chests), len(pools), len(blocks)) == (37, 14, 11, 28)
    files[DATA+"loot_table/gameplay/scavenging.json"] = dict(type=MC+"entity", pools=pools)
    return dict(chests=chests, blocks=blocks)


def build(jar):
    files = {"horizon-mod.toml": MANIFEST.encode(),
             DATA+"license.txt": (ROOT/"LICENSES/FarmersDelight.txt").read_bytes()}
    tags = tag_values(jar)
    cuts, meals, create, unlocks = [], [], [], []
    aliases = {}
    blocks = set()
    for path in sorted(jar.namelist()):
        if path.endswith("/"):
            continue
        if path.startswith(ASSETS):
            if "/blockstates/" in path:
                blocks.add(Path(path).stem)
                files[path] = read(jar, path)
            elif "/models/" in path:
                model = read(jar, path)
                # The old skillet_cooking override points at a Java-only
                # builtin/entity renderer. Keep the actual 3-D skillet.
                model.pop("overrides", None)
                if model.get("parent") == "builtin/entity":
                    model = {"parent": FD+"item/skillet"}
                files[path] = model
            else:
                files[path] = jar.read(path)
        elif path.startswith(DATA+"advancement/"):
            advancement = read(jar, path)
            # Match the enabled crop crate recipes (FD's default configuration).
            if advancement.get("neoforge:conditions") == [{"type": FD+"vanilla_crates_enabled"}]:
                del advancement["neoforge:conditions"]
            # 26.3 indexes RecipeUnlockedTrigger by the plural recipes field.
            # Validate against the server codec before loading the advancement tree.
            for criterion in advancement["criteria"].values():
                if criterion["trigger"] == MC+"recipe_unlocked":
                    conditions = criterion["conditions"]
                    conditions["recipes"] = conditions.pop("recipe")
                elif criterion["trigger"] in (MC+"placed_block", MC+"default_block_use"):
                    conditions = criterion["conditions"]
                    pred, = conditions["location"]
                    if pred["condition"] == MC+"block_state_property":
                        assert set(pred) == {"block", "condition"}
                        block = dict(blocks=pred["block"])
                    else:
                        assert pred["condition"] == MC+"location_check"
                        block = pred["predicate"]["block"]
                    conditions["location"] = dict(type=MC+"match_block", **block)
                elif criterion["trigger"] == MC+"player_hurt_entity":
                    conditions = criterion["conditions"]
                    entity, = conditions["entity"]
                    conditions["entity"] = entity
                    entity["type"] = entity.pop("condition")
                    damage = conditions["damage"]["type"]
                    for pred in (entity["predicate"], damage["direct_entity"]):
                        pred[MC+"entity_type"] = pred.pop("type")
                    for tag in damage["tags"]:
                        tag["id"] = "#"+tag["id"]
            if path == DATA+"advancement/main/root.json":
                advancement["display"]["background"] = MC+"block/bricks"
            files[path] = advancement
        elif path.startswith(("data/create/tags/block/", "data/create/tags/item/",
                              "data/createaddition/tags/item/")) and path.endswith(".json"):
            # Keep these additions under our own namespace. Claiming the target
            # namespace in the manifest would prevent the companion from loading.
            _, owner, _, kind, name = path.split("/", 4)
            target = f"{DATA}tags/{kind}/{owner}/{name}"
            aliases[target] = path
            files[target] = jar.read(path)
        elif path.startswith(DATA+"recipe/"):
            r = read(jar, path)
            if r["type"] in (FD+"cooking", FD+"cutting"):
                compile_kitchen(r, tags, cuts, meals)
                if r["type"] == FD+"cooking":
                    assert path == DATA+"recipe/cooking/"+meals[-1][1].split(":")[1]+".json"
                    adv = read(jar, path.replace("/recipe/", "/advancement/recipes/"))
                    criteria = [v["conditions"]["items"] for v in adv["criteria"].values()
                                if v["trigger"] == MC+"inventory_changed"]
                    assert len(criteria) == 1 and len(criteria[0]) == 1
                    ids = criteria[0][0]["items"]
                    unlocks.append([ids] if isinstance(ids, str) else ids)
            elif r["type"].startswith("create:"):
                r.pop("neoforge:conditions", None)
                create.append(r)
            elif r["type"].startswith("immersiveengineering:"):
                # Retain the mod_loaded guard and the original machine codec.
                files[path] = r
            elif r["type"] in (FD+"dough", FD+"food_serving"):
                files[path] = r
            elif r["type"].startswith(MC):
                files[path] = convert_recipe(r)
        elif path.startswith(DATA+"loot_table/blocks/"):
            files[path] = loot(read(jar, path))
        elif path.startswith((DATA+"damage_type/", "data/minecraft/tags/damage_type/",
                              DATA+"tags/item/", DATA+"tags/block/", "data/minecraft/tags/block/",
                              "data/minecraft/tags/item/", "data/c/tags/block/")):
            files[path] = read(jar, path)
    for k, vs in tags.items():
        if k.startswith("c:"):
            files["data/c/tags/item/"+k[2:]+".json"] = dict(values=vs)
    # In 26.3 CropBlock and getGrowthSpeed consult separate soil tags.
    # RichSoilFarmlandBlock in 1.21.1 supplies both through FarmBlock hooks.
    for tag in ("supports_crops", "grows_crops"):
        files[f"data/minecraft/tags/block/{tag}.json"] = dict(values=[FD+"rich_soil_farmland"])
    # Preserve the 1.21.1 names for data packs. Vanilla 26.3 moved the
    # light exemption to a different tag and folded tall flowers into flowers.
    files["data/minecraft/tags/block/overrides_mushroom_light_requirement.json"] = dict(
        values=["#minecraft:mushroom_grow_block"])
    files["data/minecraft/tags/block/tall_flowers.json"]["values"].extend(
        MC+name for name in ("sunflower", "lilac", "peony", "rose_bush", "pitcher_plant"))
    crops(jar, files)
    trades(files)
    for path in (DATA+"enchantment/backstabbing.json", "data/minecraft/tags/enchantment/non_treasure.json"):
        files[path] = read(jar, path)
    files[DATA+"horizon/entity_type/rotten_tomato.json"] = dict(
        template=MC+"snowball", item=FD+"rotten_tomato", damage=0.0)
    files[DATA+"horizon/menu/cooking_pot.json"] = dict(slots=9, results=[6, 8], data_slots=4)
    for name in sorted(blocks):
        decl = declare_block(name, files[ASSETS+"blockstates/"+name+".json"])
        files[DATA+"horizon/block/"+name+".json"] = decl
        if name.endswith("sign"):
            convert_sign(files, name, decl["wood_type"], aliases)
        if decl["item"] and name.endswith("sign"):
            files.setdefault(DATA+"loot_table/blocks/"+name+".json",
                             dict(type=MC+"block", pools=[simple_drop(name)]))
    for name, info in ITEMS.items():
        if name not in blocks or name == "rice":
            files[DATA+"horizon/item/"+name+".json"] = declare_item(name, info)
        files[ASSETS+"items/"+name+".json"] = dict(model=dict(type=MC+"model", model=FD+"item/"+name))
    # Resolve the two NeoForge data maps against this JAR. Tachyon reads the
    # same chances from its built-in 26.3 context providers.
    def components(id):
        name = id.removeprefix(FD)
        kind = "block" if name in blocks and name != "rice" else "item"
        return files[DATA+"horizon/"+kind+"/"+name+".json"].setdefault("components", {})
    fuels = read(jar, "data/neoforge/data_maps/item/furnace_fuels.json")
    for key, value in fuels["values"].items():
        for id in tags[key[1:]] if key.startswith("#") else [key]:
            components(id)[MC+"cooking_fuel"] = dict(burn_time=value["burn_time"],
                                                     speed_multiplier=MC+"cooking/speed_default")
    # NeoForge removals override the wooden cabinet tag and inherited barrel fuel.
    for id in fuels["remove"]:
        item = components(id)
        item.pop(MC+"cooking_fuel", None)
        item["!"+MC+"cooking_fuel"] = {}
    providers = {0.3: "low", 0.5: "low_medium", 0.65: "medium", 0.85: "medium_high", 1: "always_add_one"}
    compost = read(jar, "data/neoforge/data_maps/item/compostables.json")
    for id, value in compost["values"].items():
        components(id)[MC+"compostable"] = dict(layers=MC+"compostable/"+providers[value["chance"]])
    files[DATA+"horizon/creative_tab/main.json"] = dict(
        title="itemGroup.farmersdelight", icon=FD+"stove", items=[FD+k for k in ITEMS])
    for effect, color in (("comfort", 14545909), ("nourishment", 15971072)):
        files[DATA+"horizon/mob_effect/"+effect+".json"] = dict(category="beneficial", color=color)
    remainders = {FD+k: MC+v["container"] for k, v in ITEMS.items() if "container" in v}
    remainders[MC+"milk_bucket"] = MC+"bucket"
    index = {"cuts": cuts, "meals": meals, "remainders": remainders, "create": create, "unlocks": unlocks}
    index["loot"] = bonus_loot(jar, files)
    return files, index, aliases


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("jar", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--update-recipes", action="store_true")
    args = parser.parse_args()
    if hashlib.sha256(args.jar.read_bytes()).hexdigest() != SHA:
        parser.error("expected Farmer's Delight 1.21.1-1.3.4 (NeoForge)")
    with zipfile.ZipFile(args.jar) as jar:
        files, index, aliases = build(jar)
        # Keep unchanged resources solely in the player's JAR. Store only
        # the declaration and conversion deltas needed by the Rust importer.
        patches, copy = {}, []
        for path, value in sorted(files.items()):
            if isinstance(value, bytes):
                if path == DATA+"license.txt":
                    continue
                if path == "horizon-mod.toml":
                    patches[path] = value.decode()
                continue
            data = json.loads(json.dumps(value).replace('"minecraft:chain"', '"minecraft:iron_chain"'))
            files[path] = data
            if path in jar.NameToInfo and data == read(jar, path):
                if not path.startswith(ASSETS):
                    copy.append(path)
                files[path] = jar.read(path)
            else:
                patches[path] = data
    overlay = dict(sha256=SHA, size=args.jar.stat().st_size, copy=copy, aliases=aliases, patches=patches)
    def compact(obj):
        return json.dumps(obj, separators=(",", ":"))
    for target, data in ((INDEX, index), (INDEX.with_name("overlay.json"), overlay)):
        if args.update_recipes:
            lines = []
            for k, v in data.items():
                if isinstance(v, list):
                    part = "[\n    "+",\n    ".join(map(compact, v))+"\n  ]"
                elif isinstance(v, dict):
                    part = "{\n    "+",\n    ".join(compact(key)+": "+compact(x)
                                                     for key, x in v.items())+"\n  }"
                else:
                    part = compact(v)
                lines.append(compact(k)+": "+part)
            target.write_text("{\n  "+",\n  ".join(lines)+"\n}\n", encoding="utf8")
        if json.loads(target.read_text()) != data:
            parser.error(f"{target} differs from the JAR")
    with zipfile.ZipFile(args.output, "w") as out:
        for path, content in sorted(files.items()):
            if not isinstance(content, bytes):
                content = compact(content).encode()
            out.writestr(zipfile.ZipInfo(path), content, compress_type=zipfile.ZIP_DEFLATED)
    print(len(files), "files,", len(index["cuts"]), "cutting,", len(index["meals"]), "cooking,",
          len(index["create"]), "Create")


if __name__ == "__main__":
    main()
