"""Convert 1.21 entity cubes into Tachyon block models, retaining the JAR's 64x32 UVs."""
from math import cos, sin, radians


def face(u, v, w, h):
    return {"uv": [u/4, v/2, (u+w)/4, (v+h)/2], "texture": "#all"}


def cube(low, high, v, w, h, d, angle=0):
    # ModelPart uses an unfolded cuboid. Minecraft flips Y and Z when
    # rendering a sign, so the front (+Z) uses the first wide strip.
    faces = dict(south=face(d, v+d, w, h), north=face(2*d+w, v+d, w, h),
                 east=face(d+w, v+d, d, h), west=face(0, v+d, d, h),
                 up=face(d, v, w, d), down=face(d+2*w, v, -w, d))
    part = {"from": low, "to": high, "faces": faces}
    if angle:
        part["rotation"] = dict(origin=[8, 0, 8], axis="y", angle=angle)
    return part


def chain(x, width, y, top, u, length, angle, tilt=0):
    # Pre-rotate the centre into the local frame of a crossed chain.
    dx = x*cos(radians(tilt))
    dz = x*sin(radians(tilt))
    z = round(8+dz, 5)
    return {"from": [round(8+dx-width/2, 5), y, z],
            "to": [round(8+dx+width/2, 5), top, z],
            "rotation": dict(origin=[8, 0, 8], axis="y", angle=angle+tilt),
            "faces": dict(south=face(u, 6, width, length),
                          north=face(u+2*width, 6, -width, length))}


def shapes(hanging, wall, attached, angle):
    if not hanging:
        if wall:
            return [cube([0, 4.33333, .33333], [16, 12.33333, 1.66667], 0, 24, 12, 2)]
        post = cube([7.33333, 0, 7.33333], [8.66667, 9.33333, 8.66667], 14, 2, 14, 2, angle)
        del post["faces"]["up"]
        return [post, cube([0, 9.33333, 7.33333], [16, 17.33333, 8.66667], 0, 24, 12, 2, angle)]
    parts = [cube([1, 0, 7], [15, 10, 9], 12, 14, 10, 2, angle)]
    if wall:
        parts.append(cube([0, 14, 6], [16, 16, 10], 0, 16, 2, 4))
    if attached:
        parts.append(chain(0, 12, 10, 16, 14, 6, angle))
    else:
        for x in (-5, 5):
            for u, tilt in ((0, 45), (6, -45)):
                parts.append(chain(x, 3, 10, 14 if wall else 16, u, 4 if wall else 6, angle, tilt))
    return parts


def convert_sign(files, name, wood, aliases):
    wall, hanging = "wall_" in name, "hanging_" in name
    assets = "assets/farmersdelight/"
    texture = ("hanging_" if hanging else "")+wood.split(":")[1]
    source = assets+"textures/entity/signs/"+("hanging/" if hanging else "")+wood.split(":")[1]+".png"
    target = assets+"textures/block/signs/"+texture+".png"
    files[target] = files[source]
    aliases[target] = source
    variants = {}
    for attached in ([False, True] if hanging and not wall else [False]):
        for i in range(4 if wall else 16):
            if wall:
                condition = "facing="+["south", "west", "north", "east"][i]
            else:
                condition = "rotation="+str(i)
                if hanging:
                    condition += ",attached="+str(attached).lower()
            tilt = 0 if wall else i % 4
            form = ("wall_" if wall else "")+("hanging_" if hanging else "")
            suffix = ("attached_" if attached else "")+str(tilt)
            template = "signs/"+form+"template_"+suffix
            model = "signs/"+name+"_"+suffix
            files[assets+"models/block/"+template+".json"] = dict(
                ambientocclusion=False, elements=shapes(hanging, wall, attached, -22.5*tilt))
            files[assets+"models/block/"+model+".json"] = dict(
                parent="farmersdelight:block/"+template,
                textures=dict(all="farmersdelight:block/signs/"+texture, particle="minecraft:block/spruce_planks"))
            variants[condition] = dict(model="farmersdelight:block/"+model, y=(i if wall else i//4)*90)
    files[assets+"blockstates/"+name+".json"] = dict(variants=variants)
