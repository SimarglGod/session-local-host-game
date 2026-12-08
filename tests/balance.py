# -*- coding: utf-8 -*-
"""Сводка баланса: параллельные прогоны полной сессии ботами по всем классам.

    python tests/balance.py [--jobs 8] [--map campus] [--wave 37] [--god 1.0]
                            [--coop 4 --coopmap complex] [--classes spammer,patcher] [--timeout 900]

Каждый класс запускается отдельным процессом (tests/smoke.py) без послаблений; результаты
сводятся в таблицу: итог, волна, время игры, убийства, урон, сколько раз бот ложился, число
улучшений, здоровье разработчика. Журнал каждого прогона пишется в tests/_logs/<класс>.log,
строка таблицы печатается сразу после завершения прогона.
"""
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
LOGS = os.path.join(HERE, '_logs')
CLASSES = ('spammer', 'autocomplete', 'context', 'orchestrator', 'compiler', 'deployer', 'pusher', 'patcher')
HDR = '%-26s %-9s %5s %9s %7s %11s %6s %5s %9s'


def arg(name, default):
    return sys.argv[sys.argv.index(name) + 1] if name in sys.argv else default


def parse(out):
    m = re.search(r'итог: фаза (\w+), волна (\d+), время игры ([\d.]+) с', out)
    if not m:
        return dict(phase='ошибка', wave=0, time=0.0, raw=out[-300:].replace('\n', ' '))
    res = dict(phase=m.group(1), wave=int(m.group(2)), time=float(m.group(3)))
    res['kills'] = sum(int(x) for x in re.findall(r'убийств (\d+)', out))
    res['dmg'] = sum(float(x) for x in re.findall(r'урон ([\d.]+)', out))
    res['downs'] = sum(int(x) for x in re.findall(r'лежал (\d+)', out))
    ups = [int(x) for x in re.findall(r'улучшений (\d+)', out)]
    res['ups'] = max(ups) if ups else 0
    dev = re.search(r'разработчик: ([\d.]+) / ([\d.]+)', out)
    res['dev'] = (float(dev.group(1)) / float(dev.group(2)) * 100.0) if dev else -1.0
    return res


def run(job):
    label, log_name, bots, wave, map_name, cls, god, timeout = job
    os.makedirs(LOGS, exist_ok=True)
    path = os.path.join(LOGS, log_name + '.log')
    t0 = time.perf_counter()
    with open(path, 'w', encoding='utf-8') as f:
        p = subprocess.Popen([sys.executable, '-X', 'utf8', '-B', os.path.join(HERE, 'smoke.py'), str(bots), str(wave), map_name, cls,
                              str(god)], cwd=ROOT, stdout=f, stderr=subprocess.STDOUT)
        try:
            p.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()
            return label, dict(phase='тайм-аут', wave=0, time=time.perf_counter() - t0, kills=0, dmg=0.0, downs=0,
                               ups=0, dev=-1.0), path
    with open(path, encoding='utf-8', errors='replace') as f:
        out = f.read()
    return label, parse(out), path


def row(label, r):
    if r['phase'] == 'ошибка':
        return '%-26s ОШИБКА: %s' % (label, r['raw'])
    name = {'victory': 'победа', 'defeat': 'поражение', 'тайм-аут': 'тайм-аут'}.get(r['phase'], r['phase'])
    return '%-26s %-9s %5d %9.0f %7d %11.0f %6d %5d %8.0f%%' % (
        label, name, r['wave'], r['time'], r['kills'], r['dmg'], r['downs'], r['ups'], r['dev'])


def main():
    jobs = int(arg('--jobs', '8'))
    wave = int(arg('--wave', '37'))
    map_name = arg('--map', 'campus')
    god = float(arg('--god', '1.0'))
    coop = int(arg('--coop', '0'))
    coopmap = arg('--coopmap', 'complex')
    timeout = float(arg('--timeout', '900'))
    classes = arg('--classes', ','.join(CLASSES)).split(',')
    work = [(c, c, 1, wave, map_name, c, god, timeout) for c in classes if c in CLASSES]
    if coop:
        work.append(('кооператив ×%d (%s)' % (coop, coopmap), 'coop', coop, wave, coopmap, 'mixed', god, timeout))
    print(HDR % ('класс', 'итог', 'волна', 'время с', 'убийств', 'урон', 'лёг', 'улучш', 'разраб. %'), flush=True)
    wins = 0
    done = 0
    with ThreadPoolExecutor(max_workers=max(1, jobs)) as ex:
        for label, r, path in ex.map(run, work):
            done += 1
            if r['phase'] == 'victory':
                wins += 1
            print(row(label, r), flush=True)
    print('побед: %d из %d' % (wins, done))
    return 0


if __name__ == '__main__':
    sys.exit(main())
