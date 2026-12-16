"""Legacy packet beside Aether FM (ADR-0125, FM-13): the reference model.

Built from public specifications only: AX.25 2.2 (TAPR) for the frame, its address field and
HDLC's flags, bit stuffing and frame check sequence; Bell 202 for 1200 baud AFSK. Dire Wolf
(GPL-2.0) is used as a test instrument, never read for code.

`hdlc` is the bit layer (FCS, stuffing, NRZI, a streaming deframer), `afsk` the 1200 baud
modem, `ax25` the frame's address field and UI frames.
"""
