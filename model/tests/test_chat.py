"""Aether Chat's records (ADR-0154): format, stream reading, the datagram's body."""

from __future__ import annotations

import hashlib
import random

import pytest

from aether_model.chat import records as r


def test_varints_are_minimal_leb128():
    assert r.encode_varint(0, 3) == b"\x00"
    assert r.encode_varint(127, 3) == b"\x7f"
    assert r.encode_varint(128, 3) == b"\x80\x01"
    assert r.encode_varint(r.MAX_COUNTER, 3) == b"\xff\xff\x7f"
    with pytest.raises(ValueError):
        r.encode_varint(r.MAX_COUNTER + 1, 3)
    for value in (0, 1, 127, 128, 300, 16383, 16384, r.MAX_COUNTER):
        encoded = r.encode_varint(value, 3)
        assert r.decode_varint(encoded, 0, 3) == (value, len(encoded))
    with pytest.raises(r.Malformed):
        r.decode_varint(b"\x80\x00", 0, 3)  # not minimal
    with pytest.raises(r.Malformed):
        r.decode_varint(b"\x80\x80\x80\x01", 0, 3)  # too long
    with pytest.raises(r.Incomplete):
        r.decode_varint(b"\x80", 0, 3)


def test_a_text_record_is_header_counter_length_payload():
    record = r.text(5, "QSL", precedence=r.Precedence.PRIORITY, ack_asked=True)
    assert record.encode() == bytes([0x10 | 0x02 | 0x04, 5, 3]) + b"QSL"
    back, end = r.read_record(record.encode())
    assert back == record and end == 6


def test_an_acknowledgement_refers_to_its_message():
    record = r.ack(7, 300, r.AckKind.WILL_DO, "en route")
    encoded = record.encode()
    # header ACK | refers; counter 7; length = 2 (refers varint) + 1 + 8
    assert encoded[:3] == bytes([0x30 | r.FLAG_REFERS, 7, 11])
    back, _ = r.read_record(encoded)
    assert back.refers == 300
    assert r.read_ack(back) == (r.AckKind.WILL_DO, "en route")
    with pytest.raises(ValueError):
        r.Record(r.Kind.ACK, 1, b"\x01").encode()
    with pytest.raises(r.Malformed):
        r.read_record(bytes([0x30, 1, 1, 1]))


def test_counters_follow_the_kind():
    with pytest.raises(ValueError):
        r.Record(r.Kind.TEXT, 0, b"x").encode()
    with pytest.raises(ValueError):
        r.Record(r.Kind.RECEIPT, 1, b"\x00").encode()
    with pytest.raises(ValueError):
        r.Record(r.Kind.FILE_DATA, 0, b"\x00").encode()
    with pytest.raises(r.Malformed):
        r.read_record(bytes([0x10, 0, 1]) + b"x")
    with pytest.raises(r.Malformed):
        r.read_record(bytes([0x00, 1, 0]))


def test_an_unknown_kind_is_stepped_over():
    unknown = r.Record(15, 9, b"later")
    data = unknown.encode() + r.text(10, "after").encode()
    first, second = r.read_all(data)
    assert not first.known and first.payload == b"later"
    assert second.known and r.read_text(second) == "after"


def test_the_stream_reader_takes_any_cut():
    rng = random.Random(4)
    stream = [
        r.Greeting(store=0xA1B2C3D4, have_up_to=12, tactical="EOC", incident="Flood 3").record(),
        r.text(1, "Shelter 3 open, 40 cots"),
        r.receipt(12),
        r.ack(2, 9, r.AckKind.UNDERSTOOD),
        r.text(3, "x" * 400, precedence=r.Precedence.EMERGENCY),
    ]
    data = b"".join(rec.encode() for rec in stream)
    for _ in range(50):
        reader = r.StreamReader()
        got: list[r.Record] = []
        pos = 0
        while pos < len(data):
            step = rng.randint(1, 40)
            got += reader.feed(data[pos : pos + step])
            pos += step
        assert got == stream
        assert not reader.buffer


def test_a_malformed_record_stops_the_stream():
    reader = r.StreamReader()
    with pytest.raises(r.Malformed):
        reader.feed(r.text(1, "ok").encode() + b"\x10\x80\x80\x80\x01")
    assert reader.broken
    with pytest.raises(r.Malformed):
        reader.feed(b"")


def test_the_records_before_a_malformed_one_stand_and_the_rest_is_text():
    reader = r.StreamReader()
    good = r.text(1, "ok").encode()
    bad = b"\x10\x80\x80\x80\x01 and words"
    records, rest = reader.feed_or_rest(good + bad[:3])
    assert [r.read_text(x) for x in records] == ["ok"] and rest is None
    records, rest = reader.feed_or_rest(bad[3:])
    assert records == [] and rest == bad
    assert reader.feed_or_rest(b"more") == ([], b"more")


def test_a_greeting_round_trips_and_skips_unknown_items():
    greeting = r.Greeting(store=7, have_up_to=200, tactical="Net", exercise="")
    record = greeting.record()
    assert r.Greeting.read(record) == greeting
    extra = r.Record(r.Kind.GREETING, 0, record.payload + bytes([9, 2]) + b"zz")
    assert r.Greeting.read(extra) == greeting


def test_a_file_offer_and_its_data():
    data = b"\x89PNG..." * 10
    offer = r.FileOffer(len(data), hashlib.sha256(data).digest(), "image/png", "map.png")
    record = offer.record(4, precedence=r.Precedence.PRIORITY)
    assert r.FileOffer.read(record) == offer
    piece = r.file_data(4, 128, data[:32])
    assert r.read_file_data(piece) == (128, data[:32])
    assert r.read_file_end(r.file_end(4, r.FileEnd.COMPLETE)) == r.FileEnd.COMPLETE
    # the receiver's want is file data with no bytes, under the sender's counter
    want = r.file_want(4, len(data))
    assert want.kind == r.Kind.FILE_DATA and want.counter == 4
    assert r.read_file_data(want) == (len(data), b"")
    assert want.encode() == bytes([0x60, 4, 1, len(data)])


def test_a_chat_datagram_names_whom_it_is_for():
    datagram = r.ChatDatagram(
        store=99, records=(r.text(1, "CQ net"), r.checkin(2, r.CHECKIN_TRAFFIC, "1 msg")), to=""
    )
    assert r.ChatDatagram.decode(datagram.encode()) == datagram
    to_one = r.ChatDatagram(store=99, records=(r.text(3, "hi"),), to="kk4oda-1")
    assert r.ChatDatagram.decode(to_one.encode()).to == "KK4ODA-1"
    with pytest.raises(ValueError):
        r.ChatDatagram(store=1, records=(r.Greeting(store=1).record(),)).encode()
    with pytest.raises(r.Malformed):
        r.ChatDatagram.decode(bytes([0]) + b"\x00\x00\x00\x01")


def test_longest_record_fits_and_one_more_byte_does_not():
    assert len(r.text(1, "x" * r.MAX_LENGTH).encode()) == 1 + 1 + 2 + r.MAX_LENGTH
    with pytest.raises(ValueError):
        r.text(1, "x" * (r.MAX_LENGTH + 1)).encode()


def test_the_acceptance_carries_the_chat_bit_in_byte_1():
    from aether_model.link.frames import CAP_CHAT, AcceptFrame, is_acceptance

    frame = AcceptFrame(5, 133, chat=True)
    encoded = frame.encode()
    assert encoded[1] == 0x01 and is_acceptance(encoded)
    assert AcceptFrame.decode(encoded) == frame
    assert frame.capabilities() & CAP_CHAT
    assert not AcceptFrame(5, 133).capabilities() & CAP_CHAT


def test_a_roll_call_names_each_stations_slot_in_order():
    roll = r.RollCall(("EOC", "kk4oda-1", "W4TGA"), slot_ds=80, gap_ds=15)
    record = roll.record(3, precedence=r.Precedence.PRIORITY)
    back = r.RollCall.read(r.read_record(record.encode())[0])
    assert back.stations == ("EOC", "KK4ODA-1", "W4TGA")
    assert back.slot_start_s("eoc") == pytest.approx(1.5)
    assert back.slot_start_s("W4TGA") == pytest.approx(17.5)
    assert back.slot_start_s("ND1J") is None
    with pytest.raises(ValueError):
        r.RollCall((), slot_ds=80, gap_ds=15).record(1)
    with pytest.raises(r.Malformed):
        r.RollCall.read(r.Record(r.Kind.ROLL_CALL, 1, b"\x0f\x50"))


def test_a_datagrams_receipt_names_the_message_it_confirms():
    record = r.read_record(r.receipt(2, refers=5).encode())[0]
    assert record.refers == 5 and r.read_receipt(record) == 2
