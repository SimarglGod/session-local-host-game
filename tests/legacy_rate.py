"""Run historical 30 Hz fixtures without changing the production default."""
import runpy
import sys
from pathlib import Path

script = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(script.parent))
sys.path.insert(0, str(script.parent.parent))
import sgame.config as config

config.TICK_HZ = 30
config.DT = 1 / 30
sys.argv = [str(script), *sys.argv[2:]]
runpy.run_path(str(script), run_name="__main__")
