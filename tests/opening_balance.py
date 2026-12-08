"""Record the early session with the stock bots and normal difficulty."""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from sgame.bots import Bots
from sgame.classes.base import CLASS_ORDER
from sgame.world import World


class ObservedWorld(World):
    def __init__(self, map_name, seed):
        super().__init__(map_name, seed=seed)
        self.hit_sources = {}
        self.damage = defaultdict(Counter)

    def spawn_enemy(self, *args, **kwargs):
        enemy = super().spawn_enemy(*args, **kwargs)
        if enemy is not None:
            self.hit_sources.setdefault(enemy.ctx, enemy.def_.key)
        return enemy

    def hurt_player(self, player, damage, ctx=None, kind=0):
        dealt = super().hurt_player(player, damage, ctx, kind)
        if dealt:
            self.damage['player'][self.hit_sources.get(ctx, getattr(ctx, 'origin', 'contact'))] += dealt
        return dealt

    def hurt_dev(self, target, damage, ctx=None):
        dealt = super().hurt_dev(target, damage, ctx)
        if dealt and target in self.devs:
            self.damage['developer'][self.hit_sources.get(ctx, getattr(ctx, 'origin', 'contact'))] += dealt
        return dealt


def run(class_id, map_name, seed, waves, limit):
    world = ObservedWorld(map_name, seed)
    world.bots = Bots(world)
    player = world.add_player('opening', class_id, class_id, bot=True)
    world.start()
    peak, start, wave = 0, 0.0, 0
    while world.time < limit and world.phase not in ('defeat', 'victory'):
        world.step()
        if world.dir.wave != wave:
            wave = world.dir.wave
            start = world.time
            peak = 0
            world.damage.clear()
        peak = max(peak, len(world.enemies))
        if wave and (world.phase in ('break', 'defeat', 'victory') or world.time >= limit):
            yield dict(class_id=class_id, seed=seed, map=map_name, wave=wave, result=world.phase,
                       seconds=round(world.time - start, 1), total=world.dir.total, peak=peak,
                       kills=player.kills, hp=round(max(0, player.hp), 1),
                       dev_hp=[round(dev.hp, 1) for dev in world.devs if dev.kind == 'dev'],
                       upgrades=len(player.up_list), wallet=player.wallet,
                       damage={key: {source: round(amount, 1) for source, amount in amounts.most_common(5)}
                               for key, amounts in world.damage.items()})
            if wave >= waves or world.phase != 'break':
                break
            while world.phase == 'break':
                world.step()
                world.fx.clear()
                world.pspawn.clear()
                world.pdespawn.clear()
                player.msgs.clear()
        world.fx.clear()
        world.pspawn.clear()
        world.pdespawn.clear()
        player.msgs.clear()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('classes', nargs='*', choices=CLASS_ORDER)
    parser.add_argument('--map', default='campus')
    parser.add_argument('--seed', type=int, default=1)
    parser.add_argument('--waves', type=int, default=6)
    parser.add_argument('--seconds', type=int, default=650)
    args = parser.parse_args()
    for class_id in args.classes or CLASS_ORDER:
        for row in run(class_id, args.map, args.seed, args.waves, args.seconds):
            print(json.dumps(row, ensure_ascii=False), flush=True)


if __name__ == '__main__':
    main()
