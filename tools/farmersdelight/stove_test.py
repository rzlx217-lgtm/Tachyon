"""Check stove contact damage in an isolated world using the player's package."""

import argparse
from pathlib import Path

from heat_test import instance, wait_for


def check_stove(send):
    def command(text):
        return send('command ' + text)

    def health():
        return send('status')['player']['health']

    def cow_health():
        cows = send('entities 10 minecraft:cow')['entities']
        return next((cow['health'] for cow in cows
                     if 3 <= cow['pos'][0] < 4 and cow['pos'][1] == 106
                     and 0 <= cow['pos'][2] < 1), None)

    def stove(x, lit):
        prop = 'lit=' + str(lit).lower()
        send(f'setblock {x} 105 0 farmersdelight:stove[{prop}]')
        wait_for(lambda: prop in send(f'block {x} 105 0')['state'])

    command('fill -4 104 -5 5 104 4 minecraft:stone')
    command('fill -4 105 -5 5 110 4 minecraft:air')
    command('tp @s 0.5 105 -2.5 0 20')
    command('gamerule minecraft:natural_health_regeneration false')
    stove(0, False)
    stove(3, False)
    # A cow summoned with NoAI can stay suspended with OnGround=0. Let a
    # normal cow land on the cold grill and keep it there when it panics.
    send('fill 2 106 -1 4 107 1 minecraft:glass')
    send('fill 3 106 0 3 107 0 minecraft:air')
    command('summon minecraft:cow 3.5 106.5 0.5 {PersistenceRequired:1b}')
    wait_for(lambda: cow_health() is not None)
    before = cow_health()
    send('wait 16')
    assert cow_health() == before == 10
    stove(3, True)
    wait_for(lambda: (hp := cow_health()) is not None and hp < before, 6)
    damaged = cow_health()
    stove(3, False)
    print('PASS cow on stove', before, damaged, flush=True)
    command('gamemode survival @s')
    wait_for(lambda: not send('status')['creative'])
    command('tp @s 0.5 106 0.5 0 35')

    def on_grill():
        player = send('status')['player']
        return player['on_ground'] and player['position'] == [0.5, 106.0, 0.5]

    wait_for(on_grill)
    initial = health()
    send('wait 15')
    assert health() == initial == 20
    send('key shift down')
    try:
        wait_for(lambda: send('state')['player']['sneaking'])
        send('wait 8')
        stove(0, True)
        send('wait 25')
        assert on_grill() and health() == initial, (initial, health())
        print('PASS cold stove and sneaking', initial, flush=True)
    finally:
        send('key shift up')
    wait_for(lambda: health() < initial, 6)
    hurt = health()
    command('item replace entity @s armor.feet with '
            'minecraft:iron_boots[minecraft:enchantments={"minecraft:frost_walker":1}]')
    send('wait 8')
    boots = health()
    send('wait 28')
    assert on_grill() and health() == boots, (boots, health())
    command('clear @s')
    wait_for(lambda: health() < boots, 6)
    print('PASS Frost Walker and removal', boots, health(), flush=True)
    command('effect give @s minecraft:fire_resistance 30 0 true')
    send('wait 8')
    protected = health()
    send('wait 28')
    assert on_grill() and health() == protected, (protected, health())
    print('PASS stove contact and fire resistance', initial, hurt, protected, flush=True)
    stove(0, False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('exe', 'resources', 'hmod'):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    with instance(args) as (host, _):
        check_stove(host)


if __name__ == '__main__':
    main()
