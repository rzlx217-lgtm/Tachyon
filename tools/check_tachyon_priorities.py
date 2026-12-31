"""Verify the Tachyon reference instance and local imports with the built CLI.

The instance is read-only. Temporary extractions use a new directory under the
worktree's ignored target. Output on stdout is the CLI's JSON compatibility report.
"""
import argparse
import csv
import json
from pathlib import Path
import subprocess
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
INVENTORY = ROOT / 'docs/tachyon/all-of-create-aeronautics-mods.csv'
AQUATIC = 'create_aquatic_ambitions'
MAGIC = 'easymagic'
INDUSTRY = 'create_enchantment_industry'
PRIORITIES = {
    'curios', 'geckolib', 'backpacked', 'idas', AQUATIC, 'create_submarine', MAGIC,
    'create_dragons_plus', INDUSTRY, 'farmersdelight',
    'sliceanddice', 'create_new_age', 'createdieselgenerators', 'petrochem',
    'quark', 'supplementaries',
}
EXPECTED = {
    'jars': 231,
    'missing': [],
    'player_slots': dict.fromkeys(['back', 'belt', 'body', 'head', 'linked_typewriter'], 1),
    'backpack': {'unlocked': 9, 'capacity': 45, 'banned': 53},
    'animations': 12,
    'clips': 29,
    'animated_bones': 278,
    'structure_starts': 81,
    'weighted_entries': 99,
    'gated_structures': {'ars_nouveau': 1, 'iceandfire': 2},
    'channeling': 47,
    'gated_channeling': 30,
    'machines': {
        'Atmospheric': 1, 'DieselFuel': 3, 'Ending': 7, 'Energising': 6, 'Flash': 1,
        'Freezing': 4, 'GasolineFuel': 2, 'Grinding': 5, 'Heated': 1,
        'Superheated': 1, 'TurbineFuel': 2, 'Vacuum': 1,
    },
    'gated_machines': 2,
    'slicer': {'c:tools/knife': 46, 'minecraft:axes': 23},
    'skipped_cuts': 3,
    'external_cuts': 5,
    'easy_magic': {'enabled': True, 'max_power': 15, 'catalysts': ['minecraft:lapis_lazuli'],
                   'catalyst_cost': 1, 'xp_points': 5, 'xp_levels': 0},
}


def expect(name, actual, expected):
    if actual != expected:
        raise ValueError(f'{name}: expected {expected!r}, got {actual!r}')


def verify_channeling(jar, carried, data):
    # All 47 active recipes in the reference JAR have direct item inputs.
    # Matching by relative path also detects a missing recipe replaced by an
    # unrelated one, and compares every result, its order and its probability.
    prefix = f'data/{AQUATIC}/recipe/channeling/'
    imported = {p.relative_to(carried).as_posix(): json.loads(p.read_bytes())
                for p in (carried / prefix).rglob('*.json')}
    expect('carried channeling recipes', len(imported), data['channeling'])
    gated = 0
    with zipfile.ZipFile(jar) as archive:
        for entry in archive.infolist():
            name = entry.filename
            if not (name.startswith(prefix) and name.endswith('.json')):
                continue
            if entry.file_size > 4 << 20:
                raise ValueError(f'Unexpectedly large recipe {name}')
            source = json.loads(archive.read(entry))
            if 'neoforge:conditions' in source:
                expect(name, source['neoforge:conditions'],
                       [{'type': 'neoforge:mod_loaded', 'modid': 'upgrade_aquatic'}])
                expect(f'inactive {name}', name in imported, False)
                gated += 1
                continue
            expect(name, imported.get(name), source)
    expect('excluded Upgrade Aquatic recipes', gated, data['gated_channeling'])
    for recipe in imported.values():
        expect('recipe type', recipe['type'], f'{AQUATIC}:channeling')
        expect('unresolved conditions', 'neoforge:conditions' in recipe, False)
        expect('single ingredient', len(recipe['ingredients']), 1)
        expect('normalized ingredient', list(recipe['ingredients'][0]), ['item'])
    rewards = [result for recipe in imported.values()
               if recipe['ingredients'][0]['item'] == 'minecraft:ender_eye'
               for result in recipe['results']]
    expect('ordinary Heart of the Sea', rewards, [{'id': 'minecraft:heart_of_the_sea'}])


def verify(cli, instance):
    with INVENTORY.open(encoding='utf-8-sig', newline='') as source:
        rows = list(csv.DictReader(source))
    names = sorted(p.name for p in (instance / 'mods').iterdir() if p.is_file() and p.suffix.lower() == '.jar')
    expected = sorted(row['jar_file'] for row in rows)
    expect('missing JARs', sorted(set(expected) - set(names)), [])
    expect('additional JARs', sorted(set(names) - set(expected)), [])
    expect('reference inventory', len(names), 231)
    metadata = {mod: (row['jar_file'], ver) for row in rows
                for mod, ver in zip(row['mod_id'].split(','), row['version'].split(','))}
    data = json.loads(subprocess.check_output([cli, 'tachyon', instance]))
    for key, value in EXPECTED.items():
        expect(key, data[key], value)
    expect('selected mod IDs', sorted(data['priority_versions']), sorted(PRIORITIES))
    for mod, version in data['priority_versions'].items():
        expect(mod, version, metadata[mod][1])
    expect('selected machine recipes', sum(data['machines'].values()), 34)
    scratch = ROOT / 'target'
    scratch.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch, prefix='priority-imports-') as tmp:
        for mod in (MAGIC, AQUATIC, INDUSTRY):
            out = Path(tmp) / mod
            jar = instance / 'mods' / metadata[mod][0]
            subprocess.run([cli, 'check', jar, out], check=True, stdout=subprocess.DEVNULL)
            check = json.loads((out / 'check.json').read_bytes())
            expect(f'{mod} partial port', check['verdict'], 'partly')
            expect(f'{mod} namespace', check['namespaces'], [mod])
            carried = out / 'carry'
            manifest = tomllib.loads((carried / 'horizon-mod.toml').read_text(encoding='utf-8'))
            expect(f'{mod} identity', (manifest['id'], manifest['version']), (mod, metadata[mod][1]))
            expect(f'{mod} package side', manifest['side'], 'both')
            expect(f'{mod} external code', 'native' in manifest or 'wasm' in manifest, False)
            content = carried / 'data' / mod
            if mod == MAGIC:
                tag = json.loads((content / 'tags/item/enchanting_catalysts.json').read_bytes())
                expect('table catalyst', tag['values'], data['easy_magic']['catalysts'])
                lang = json.loads((carried / 'assets/easymagic/lang/en_us.json').read_bytes())
                for key in ('reroll', 'experience.one', 'experience.many'):
                    expect(f'Easy Magic translation {key}', bool(lang.get(f'container.enchant.{key}')), True)
            elif mod == INDUSTRY:
                grinding = content / 'recipe/grinding/ars_nouveau'
                for gem, amount in [('experience_gem', 3), ('greater_experience_gem', 12)]:
                    recipe = json.loads((grinding / f'{gem}.json').read_bytes())
                    expect(gem, recipe['type'], f'{INDUSTRY}:grinding')
                    expect(gem, recipe['neoforge:conditions'],
                           [{'type': 'neoforge:mod_loaded', 'modid': 'ars_nouveau'}])
                    expect(gem, recipe['ingredients'], [{'item': f'ars_nouveau:{gem}'}])
                    expect(gem, recipe['results'], [{'id': f'{INDUSTRY}:experience', 'amount': amount}])
            else:
                verify_channeling(jar, carried, data)
    return data


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('cli', type=Path)
    parser.add_argument('instance', type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(verify(args.cli.resolve(), args.instance.resolve()), indent=2))
    except (OSError, KeyError, ValueError, zipfile.BadZipFile, subprocess.CalledProcessError) as error:
        parser.exit(1, f'Tachyon priorities: {error}\n')
