"""Diagnostic: link_speed.py with another callsign pair (argv[1], argv[2]); the rest as link_speed."""
import sys
sys.path.insert(0, "/home/user/aether-hf/bench/arsfi")
import screen
screen.CALLS.update({"a": sys.argv[1], "b": sys.argv[2]})
sys.argv = [sys.argv[0]] + sys.argv[3:]
import link_speed
link_speed.CALLS.update(screen.CALLS)
link_speed.main()
