"""Each plan's try starts, from the model engine's own call_offsets (today's frames)."""
import sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "model"))
from aether_model.frame.modes import NARROW, WIDE
from aether_model.link.granted import GrantConfig, GrantedEngine
from aether_model.link.harness import bandwidth_capabilities, phy_timing

for air, hz in ((WIDE, 2300), (NARROW, 500)):
    t = phy_timing(air.params)
    c = GrantConfig(max_mode=air.n_rungs - 1, capabilities=bandwidth_capabilities(air.params))
    e = GrantedEngine("W4ODA", t, c, seed=1)
    print(hz, "try C", round(e._try_s("C"), 3), "S", round(e._try_s("S"), 3), "H", round(e._try_s("H"), 3),
          "gaps", [round(x, 2) for x in e.call_gaps()])
    for plan in ("HH", "HHHHH", "CCCS", "SS", "HCHCHC", "HCHCHCHC"):
        print(" ", plan, [round(x, 2) for x in e.call_offsets(plan)])
    for cs in (49, 54, 59):
        print("  call_s", cs, e.tries_lasting(cs))
    c.call_pause_s = 0.0
    e = GrantedEngine("W4ODA", t, c, seed=1)
    print("  pause0 HH", [round(x, 2) for x in e.call_offsets("HHH")], "HC..", [round(x,2) for x in e.call_offsets("HCHCHCHC")])
