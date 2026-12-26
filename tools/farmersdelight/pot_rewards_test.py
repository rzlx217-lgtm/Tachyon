"""Check the recipient and retained cooking XP on isolated Tachyon worlds."""

import argparse
from pathlib import Path

from board_test import observe
from heat_test import count, instance, wait_for
from pot_test import POT, block, has_item, pot_slots


MEAL = 'minecraft:mushroom_stew'


def check_rewards(host, player, name):
    host('command scoreboard objectives add potxp dummy')
    host('command experience set @a 0 levels')
    host('command experience set @a 0 points')
    host('command clear @a')
    host('command tp HeatTest 10.5 105 -2.5')
    host(f'command tp {name} 0.5 105 -2.95 0 9')
    player('look 0 9')
    host('wait 8')

    def points(who, expected):
        # Check exact points on the server. The two servings stay below level 1.
        marker = (10, 105, 4)
        host('setblock 10 105 4 minecraft:stone')
        wait_for(lambda: block(host, marker)['block'] == 'minecraft:stone')

        def matches():
            host('command scoreboard players set result potxp -1')
            host('command execute store result score result potxp run experience query ' + who + ' points')
            host(f'command execute if score result potxp matches {expected} run setblock 10 105 4 minecraft:gold_block')
            return block(host, marker)['block'] == 'minecraft:gold_block'

        try:
            wait_for(matches, 12)
        except TimeoutError as exc:
            raise AssertionError((who, expected, host('command experience query ' + who + ' points'),
                                  player('status').get('xp'), player('status').get('experience'))) from exc
        print('PASS', who, expected, 'XP', flush=True)

    points(name, 0)
    host('setblock 0 105 0 farmersdelight:stove[lit=false]')
    host(f'setblock 0 106 0 {POT}')
    host('setblock 0 107 0 minecraft:hopper[facing=down]')
    host('setblock -1 106 0 minecraft:hopper[facing=east]')

    def cook():
        # The JAR assigns mushroom stew exactly one point per completed recipe.
        for slot, ingredient in enumerate(('brown_mushroom', 'red_mushroom')):
            host(f'command item replace block 0 107 0 container.{slot} with minecraft:{ingredient}')
        host('command item replace block -1 106 0 container.0 with minecraft:bowl')
        host('wait 30')
        slots = pot_slots(player, 0)
        assert {slots.get(300), slots.get(301)} == {'minecraft:brown_mushroom', 'minecraft:red_mushroom'}, slots
        assert slots.get(307) == 'minecraft:bowl', slots
        host('setblock 0 105 0 farmersdelight:stove[lit=true]')
        wait_for(lambda: pot_slots(player, 0).get(308) == MEAL, 40)

    cook()
    player('close')
    host('setblock 0 105 0 minecraft:hopper[facing=down]')
    has_item(host, (0, 105, 0), MEAL)
    host('wait 20')
    points(name, 0)
    # Leave the first serving in a separate chest, away from the collector.
    host('setblock 0 104 0 minecraft:chest')
    has_item(host, (0, 104, 0), MEAL)
    host('setblock 0 105 0 farmersdelight:stove[lit=false]')
    cook()
    player('click-slot 308 shift')
    wait_for(lambda: 308 not in pot_slots(player, 0))
    player('close')
    wait_for(lambda: count(player, MEAL) == 1)
    points(name, 2)
    if player is not host:
        points('HeatTest', 0)
    host('setblock 0 106 0 minecraft:air')
    host('wait 40')
    points(name, 2)
    print('PASS hopper retains XP, player claims both recipes once', flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ('exe', 'resources', 'hmod'):
        parser.add_argument(arg, type=Path)
    parser.add_argument('--lan', action='store_true', help='Collect the result as a second loopback player')
    args = parser.parse_args()
    with instance(args) as (host, _):
        host('fill -5 104 -5 12 104 5 minecraft:stone')
        host('fill -5 105 -5 12 111 5 minecraft:air')
        with observe(args, host) as player:
            check_rewards(host, player, 'PantryGuest' if args.lan else 'HeatTest')


if __name__ == '__main__':
    main()
