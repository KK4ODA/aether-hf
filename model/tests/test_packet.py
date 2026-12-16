"""Legacy packet's reference model (ADR-0125): HDLC, NRZI, AX.25 UI frames and 1200 baud AFSK."""

from __future__ import annotations

import numpy as np

from aether_model.packet import afsk, ax25, fx25, hdlc, il2p, rs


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


# ── IL2P (draft 0.6) ────────────────────────────────────────────────────

# The draft's three example packets: the AX.25 frame and the IL2P packet after its sync word,
# trailing CRC included. The draft's examples leave the header's reserved bit clear.
IL2P_EXAMPLES = (
    (
        "96 82 64 88 8A AE E4 96 96 68 90 8A 94 6F 81",
        "26 57 4D 57 F1 D2 A8 F0 6A F2 7B AD 23 BD C0 7F 00 1D 2B",
    ),
    (
        "86 A2 40 40 40 40 60 96 96 68 90 8A 94 FF 03 F0",
        "6A EA 9C C2 01 11 FC 14 1F DA 6E F2 53 91 BD 47 6C 54 54",
    ),
    (
        "96 82 64 88 8A AE E4 96 96 68 90 8A 94 65 B8 CF 30 31 32 33 34 35 36 37 38",
        "26 13 6D 02 8C FE FB E8 AA 94 2D 6A 34 43 35 3C 69 9F 0C 75 5A 38 A1 7F A5 DA D8 F6 EA"
        " 57 37 3D B1 2A B0 DE 44 A8 20 D0 1D 5A 2B 38",
    ),
)


def test_il2p_encodes_the_drafts_three_examples_exactly():
    for ax, packet in IL2P_EXAMPLES:
        assert il2p.encode(bytes.fromhex(ax), max_fec=False) == bytes.fromhex(packet)


def test_il2p_on_the_air_sets_the_max_fec_bit_and_nothing_else():
    ax = bytes.fromhex(IL2P_EXAMPLES[2][0])
    on_air = il2p.encode(ax)
    header = il2p.descramble(on_air[:13])
    plain = il2p.descramble(il2p.encode(ax, max_fec=False)[:13])
    assert header[0] == plain[0] | 0x80 and header[1:] == plain[1:]


def test_the_scrambler_and_descrambler_are_inverses():
    rng = np.random.default_rng(11)
    for n in (1, 13, 100, 239):
        data = bytes(rng.integers(0, 256, n, dtype=np.uint8))
        assert il2p.descramble(il2p.scramble(data)) == data


def test_hamming_decodes_every_codeword_with_one_bit_wrong():
    for nibble, code in enumerate(il2p.HAMMING):
        assert il2p.hamming_decode(code) == nibble
        for bit in range(7):
            assert il2p.hamming_decode(code ^ 1 << bit) == nibble


def test_reed_solomon_corrects_up_to_half_its_parity_and_refuses_more():
    rng = np.random.default_rng(3)
    for parity in (2, 16):
        for _ in range(200):
            data = bytes(rng.integers(0, 256, int(rng.integers(1, 240)), dtype=np.uint8))
            word = bytearray(data + rs.encode(data, parity))
            wrong = rng.choice(len(word), parity // 2, replace=False)
            for i in wrong:
                word[i] ^= int(rng.integers(1, 256))
            assert rs.decode(bytes(word), parity) == data + rs.encode(data, parity)
    # 12 errors against 16 parity bytes: refused, never miscorrected into another codeword
    for _ in range(100):
        data = bytes(rng.integers(0, 256, 100, dtype=np.uint8))
        word = bytearray(data + rs.encode(data, 16))
        for i in rng.choice(len(word), 12, replace=False):
            word[i] ^= int(rng.integers(1, 256))
        assert rs.decode(bytes(word), 16) is None


def test_block_sizes_put_the_large_blocks_first():
    assert il2p.block_sizes(0) == []
    assert il2p.block_sizes(239) == [239]
    assert il2p.block_sizes(240) == [120, 120]
    assert il2p.block_sizes(1023) == [205, 205, 205, 204, 204]


def _il2p_frames() -> list[bytes]:
    return [
        ax25.ui_frame("KK4ODA-1", "APRS", b"!3349.00N/08423.00W-", ("WIDE1-1",)),  # type 0
        ax25.ui_frame("KK4ODA-1", "APZ001", b"x" * 400),  # type 1, two blocks
        *(bytes.fromhex(ax) for ax, _ in IL2P_EXAMPLES),
    ]


def test_il2p_frames_deframe_back_either_polarity_and_through_byte_errors():
    frames = _il2p_frames()
    bits = il2p.packet_bits(frames, preamble=32)
    assert il2p.deframe(bits) == frames
    assert il2p.deframe([b ^ 1 for b in bits]) == frames
    # a wrong byte in each block and one sync bit wrong: still read
    damaged = list(bits)
    damaged[32] ^= 1
    start = 32 + 24
    for byte in (3, 20, 40):
        for k in range(8):
            damaged[start + 8 * byte + k] ^= 1
    assert il2p.deframe(damaged)[0] == frames[0]


def test_a_frame_with_digipeaters_goes_as_type_0_and_one_with_fields_as_type_1():
    digi = _il2p_frames()[0]
    plain = ax25.ui_frame("KK4ODA-1", "APRS", b"hello")
    for frame, kind in ((digi, 0), (plain, 1)):
        decoded = il2p.decode_header(il2p.encode(frame)[:15])
        assert decoded is not None and decoded[1] == kind


def test_il2p_frames_cross_the_modem_through_noise():
    rng = np.random.default_rng(5)
    frames = _il2p_frames()[:2]
    rate = 48000
    audio = afsk.modulate_il2p(frames, rate)
    noisy = audio + rng.normal(0, 0.05, len(audio))
    assert [h.frame for h in afsk.demodulate(noisy, rate)] == frames


#: A block Dire Wolf 1.7 sent (`gen_packets -X 16`), read off its audio: the frame, the tag that
#: came before it and the block (data then parity), as it was on the air.
FX25_DIRE_WOLF = (
    "a88aa6a84040e0ae84649ea6b4ff03f02c54686520717569636b2062726f776e20666f78206a756d7073206f76"
    "657220746865206c617a7920646f6721202031206f662034",
    0x26FF60A600CC8FDE,
    "7ea88aa6a84040e0ae84649ea6b4ef0bc0b350a19581c4d5a58dad8188c9bdddb98198bde181a8d5b5c1cd81bc"
    "d995c981d0a19581b085e9e58190bd9d858080c480bc9981d0a0b8" + "f9" * 56 + "22fd1dbf3fcbc36cab"
    "f955536a94ebe6",
)


def test_fx25_makes_the_block_dire_wolf_sent_bit_for_bit():
    frame, tag_value, raw = (FX25_DIRE_WOLF[0], FX25_DIRE_WOLF[1], FX25_DIRE_WOLF[2])
    made = fx25.block(bytes.fromhex(frame), 16)
    assert made is not None
    assert made[0].value == tag_value
    assert made[1].hex() == raw
    decoded = fx25.decode_block(made[0], bytes.fromhex(raw))
    assert decoded is not None and decoded[0].hex() == frame


def test_fx25_tags_are_far_from_each_other_and_from_flags():
    flags = int.from_bytes(bytes([hdlc.FLAG]) * 8, "little")
    for a in fx25.TAGS:
        for shift in range(8):  # a run of flags read from any bit
            rotated = ((flags >> shift) | (flags << (64 - shift))) & (2**64 - 1)
            assert (a.value ^ rotated).bit_count() > 2 * fx25.TAG_TOLERANCE
        for b in fx25.TAGS:
            if a is not b:
                assert (a.value ^ b.value).bit_count() > 2 * fx25.TAG_TOLERANCE


def test_fx25_picks_the_smallest_block_and_sends_a_long_frame_plain():
    short = ax25.ui_frame("KK4ODA-1", "APRS", b"hi")
    tag = fx25.tag_for(short, 16)
    assert tag is not None and tag.data == 32
    assert fx25.tag_for(ax25.ui_frame("KK4ODA-1", "APRS", b"x" * 256), 64) is None
    long = ax25.ui_frame("KK4ODA-1", "APRS", b"x" * 256)
    bits = fx25.frame_bits([long], preamble=8, check=64)
    assert hdlc.deframe(bits) == [long]
    assert fx25.deframe(bits) == []


def test_fx25_corrects_half_its_parity_in_bytes_and_plain_ax25_still_reads_it():
    rng = np.random.default_rng(6)
    frames = [
        ax25.ui_frame("KK4ODA-1", "APZ001", bytes(rng.integers(0, 256, n, dtype=np.uint8)))
        for n in (5, 60, 150)
    ]
    for check in fx25.CHECKS:
        bits = fx25.frame_bits(frames, preamble=16, check=check)
        assert fx25.deframe(bits) == frames
        assert hdlc.deframe(bits) == frames
        # check/2 bytes wrong in the first block's parity and data, and 5 tag bits
        damaged = list(bits)
        start = 16 * 8
        for i in range(5):
            damaged[start + 3 * i] ^= 1
        tag = fx25.tag_for(frames[0], check)
        assert tag is not None
        block_start = start + fx25.TAG_BITS
        wrong = rng.choice(tag.data + tag.check, check // 2, replace=False)
        for byte in wrong:
            damaged[block_start + 8 * int(byte) + int(rng.integers(0, 8))] ^= 1
        assert fx25.deframe(damaged)[0] == frames[0]
        assert frames[0] not in hdlc.deframe(damaged)


def test_fx25_frames_cross_the_modem_through_noise_once_each():
    rng = np.random.default_rng(7)
    frames = [ax25.ui_frame("KK4ODA-1", "APRS", f"packet {n}".encode() * 4) for n in range(3)]
    rate = 48000
    audio = afsk.modulate_fx25(frames, rate)
    noisy = audio + rng.normal(0, 0.05, len(audio))
    assert [h.frame for h in afsk.demodulate(noisy, rate)] == frames
