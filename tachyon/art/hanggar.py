"""Package the free-build hangar with the add-on's own block models. No game resources."""
import argparse
import base64
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PACK = ROOT / 'tachyon/content/_create_addons/create_quantum'
ART = PACK / 'assets/create_quantum'


def read(path):
    return json.loads(path.read_text(encoding='utf-8'))


def image(path):
    return 'data:image/png;base64,' + base64.b64encode(path.read_bytes()).decode('ascii')


def model(part, sprites, swatches):
    name = 'rocket_tank_full' if part == 'rocket_tank' else part
    obj = read(ART / f'models/block/{name}.json')
    for key, value in obj['textures'].items():
        path = value.split(':')[1]
        if key == 'particle':
            # The plain material stands in for the whole part in a crowded far view.
            key = swatches[part] = path.split('/')[-1]
        sprites[key] = image(ART / ('textures/' + path + '.png'))
    for el in obj['elements']:
        x, y, z = el['from']
        u, v, w = el['to']
        for direction, face in el['faces'].items():
            face.setdefault('uv', {
                'north': [16-u, 16-v, 16-x, 16-y], 'south': [x, 16-v, u, 16-y],
                'east': [16-w, 16-v, 16-z, 16-y], 'west': [z, 16-v, w, 16-y],
                'up': [x, z, u, w], 'down': [x, 16-w, u, 16-z]
            }[direction])
    return obj['elements']


def bundle():
    sample = read(ROOT / 'docs/tachyon/Garuda-36.json')
    tandem = read(ROOT / 'docs/tachyon/Cakra-42.json')
    assert tandem['parts'] | sample['parts'] == tandem['parts']
    ids = list(dict.fromkeys([v.split('[')[0] for v in tandem['parts'].values()] + ['launch_pad', 'crew_seat', 'heavy_thruster', 'engine_bell',
                                'fuel_manifold', 'reaction_control_unit', 'landing_leg', 'thermal_radiator',
                                'navigation_beacon']))
    sprites, swatches = {}, {}
    models = {n: model(n, sprites, swatches) for n in ids}
    # A schematic sealed case drawn with our own industrial trim. Never bundle
    # a vanilla texture in the public offline guide.
    def case_panel(y, upper, sprite):
        return {'from': [0, y, 0], 'to': [16, upper, 16], 'faces': {
            d: {'texture': '#' + sprite, 'uv': [0, 0, 16, 16]}
            for d in ('north', 'south', 'west', 'east', 'up', 'down')
        }}
    models['shulker_box'] = [case_panel(0, 7, 'hull'), case_panel(7, 9, 'copper'), case_panel(9, 16, 'graphite')]
    swatches['shulker_box'] = 'graphite'
    recipes = {'shulker_box': [[' S ', ' X ', ' S '],
                               {'S': 'minecraft:shulker_shell', 'X': 'minecraft:chest'}, 1]}
    lang = read(ART / 'lang/id_id.json')
    labels = {f'create_quantum:{key.split(".")[-1]}': name for key, name in lang.items()
              if key.startswith(('block.create_quantum.', 'item.create_quantum.'))}
    labels.update({
        'minecraft:amethyst_shard': 'Serpihan Kecubung', 'minecraft:compass': 'Kompas',
        'minecraft:paper': 'Kertas', 'minecraft:glass': 'Kaca', 'minecraft:tinted_glass': 'Kaca Film',
        'minecraft:barrel': 'Tong', 'minecraft:redstone': 'Serbuk Redstone', 'minecraft:magma_block': 'Balok Magma',
        'minecraft:redstone_block': 'Balok Redstone', 'minecraft:smooth_stone': 'Batu Halus',
        'minecraft:clay_ball': 'Bola Tanah Liat', 'minecraft:red_sand': 'Pasir Merah',
        'minecraft:shulker_shell': 'Cangkang Shulker', 'minecraft:chest': 'Peti',
        'minecraft:iron_door': 'Pintu Besi', 'minecraft:repeater': 'Repeater Redstone'
    })
    for path in sorted((PACK / 'data/create_quantum/recipe').glob('*.json')):
        recipe = read(path)
        if 'pattern' not in recipe:
            continue
        key = recipe['result']['id'].split(':')[1]
        for name in recipe['key'].values():
            labels.setdefault(name, name.split(':')[1].replace('_', ' ').title())
        recipes[key] = [recipe['pattern'], recipe['key'], recipe['result'].get('count', 1)]
    return dict(sample=sample, tandem=tandem, models=models, sprites=sprites, swatches=swatches, titles=labels,
                recipes=recipes,
                logo=image(PACK / 'icon.png'))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    html = Path(__file__).with_suffix('.html.in').read_text(encoding='utf-8')
    data = json.dumps(bundle(), ensure_ascii=False, separators=(',', ':')).replace('<', r'\u003c')
    assert html.count('/*MODELS*/') == 1
    args.output.write_text(html.replace('/*MODELS*/', data), encoding='utf-8', newline='\n')


if __name__ == '__main__':
    main()
