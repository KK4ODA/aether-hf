"""Legacy packet's reference model (ADR-0125): HDLC, NRZI, AX.25 UI frames and 1200 baud AFSK."""

from __future__ import annotations

import numpy as np

from aether_model.packet import afsk, ax25, hdlc


def test_the_fcs_is_crc16_x25():
    # the check value of CRC-16/X.25 over "123456789"
    value = int.from_bytes(hdlc.fcs(b"123456789"), "little")
    assert value == 0x906E
    assert hdlc.fcs_ok(b"123456789" + hdlc.fcs(b"123456789"))
    assert not hdlc.fcs_ok(b"123456780" + hdlc.fcs(b"123456789"))


def test_stuffing_never_leaves_six_ones_and_deframes_back():
    rng = np.random.default_rng(7)
    frames = [bytes(rng.integers(0, 256, n, dtype=np.uint8)) for n in (15, 40, 256)]
    frames.append(bytes([0xFF] * 30))
    bits = hdlc.frame_bits(frames, preamble=4)
    run = longest = 0
    inside = bits[32:-16]
    for b in inside:
        run = run + 1 if b else 0
        longest = max(longest, run)
    assert longest <= 6  # six only inside the flags between frames
    assert hdlc.deframe(bits) == frames


def test_nrzi_changes_the_line_on_a_zero():
    assert hdlc.nrzi_encode([0, 1, 1, 0, 0]) == [0, 0, 0, 1, 0]


def test_a_ui_frame_reads_back_in_monitor_form():
    frame = ax25.ui_frame("KK4ODA-1", "APRS", b"!3349.00N/08423.00W-", ("WIDE1-1", "WIDE2-2"))
    assert ax25.decode(frame).monitor() == "KK4ODA-1>APRS,WIDE1-1,WIDE2-2:!3349.00N/08423.00W-"
    # the destination carries the command bit, the last address the extension bit
    assert frame[6] & 0x80 and frame[13] & 0x80 == 0 and frame[27] & 1


def test_frames_cross_the_modem_through_noise_at_48_and_12_khz():
    frames = [ax25.ui_frame("W4ODA", "APZ001", f">frame {i}".encode()) for i in range(4)]
    rng = np.random.default_rng(3)
    for rate in (48_000, 12_000):
        audio = afsk.modulate(frames, rate)
        audio = audio + 0.1 * rng.standard_normal(len(audio))
        assert [h.frame for h in afsk.demodulate(audio, rate)] == frames


def test_a_tilted_channel_is_read_by_another_slicer():
    # 6 dB more space than mark: a pre-emphasised transmitter heard flat
    frames = [ax25.ui_frame("W4ODA", "APZ001", b">tilted")]
    rate = 48_000
    audio = afsk.modulate(frames, rate)
    spec = np.fft.rfft(audio)
    f = np.fft.rfftfreq(len(audio), 1 / rate)
    spec *= np.clip(f / afsk.MARK_HZ, 0.5, 4.0)
    tilted = np.fft.irfft(spec, len(audio))
    assert [h.frame for h in afsk.demodulate(tilted, rate)] == frames
