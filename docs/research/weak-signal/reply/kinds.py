# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 3's reply candidates as tone kinds (bench only; patterns borrowed from the 500 Hz air)."""
from aether_model.frame.modes import FAST50, FAST100, TONE_CONTROL, ToneKind

R1 = ToneKind("tone100-control", 7, 56, (25,), control=True, data_num=FAST100)
R2 = ToneKind("tone50-control", 7, 56, (26,), control=True, data_num=FAST50)
KINDS = {k.name: k for k in (TONE_CONTROL, R1, R2)}
