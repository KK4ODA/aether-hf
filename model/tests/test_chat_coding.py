"""Broadcast files in coded pieces (ADR-0160): the field, the code and the records."""

from __future__ import annotations

import hashlib
import random

import pytest

from aether_model.chat import coding as c
from aether_model.chat import records as r


def test_the_field_multiplies_and_inverts() -> None:
    for a in range(1, 256):
        assert c.mul(a, c.inverse(a)) == 1
    assert c.mul(0x53, 0xCA) == c.mul(0xCA, 0x53)
    assert c.mul(2, 0x80) == 0x1D  # x^8 reduced by 0x11d


def test_a_file_piece_is_itself_and_a_repair_piece_has_no_zero() -> None:
    assert c.coefficients(2, 5) == [0, 0, 1, 0, 0]
    row = c.coefficients(70_000, 200)
    assert len(row) == 200 and all(1 <= x <= 255 for x in row)
    # the row's start does not depend on k: a filler and the sender agree
    assert c.coefficients(300, 20)[:8] == c.coefficients(300, 8)


def test_any_k_independent_pieces_give_the_file() -> None:
    rng = random.Random(4)
    data = bytes(rng.randrange(256) for _ in range(1000))
    own = c.pieces_of(data, 48)
    k = len(own)
    assert k == 21
    for trial in range(20):
        indexes = rng.sample(range(k), k // 2) + rng.sample(range(k, 10_000), k)
        rng.shuffle(indexes)
        dec = c.Decoder(k, 48)
        for i in indexes:
            dec.add(i, c.make_piece(own, i))
            if dec.needs == 0:
                break
        assert dec.needs == 0, trial
        assert dec.file(len(data)) == data


def test_a_piece_already_held_brings_nothing() -> None:
    own = c.pieces_of(b"abcdefgh" * 10, 16)
    dec = c.Decoder(len(own), 16)
    assert dec.add(7, c.make_piece(own, 7))
    assert not dec.add(7, c.make_piece(own, 7))
    assert dec.needs == len(own) - 1
    with pytest.raises(ValueError, match="not whole"):
        dec.file(80)


def test_the_records_go_and_come_back() -> None:
    fid = r.file_id(hashlib.sha256(b"x").digest())
    seal = r.Seal(file=fid, pieces=21, piece=48, sent=24, window_ds=200)
    assert r.Seal.read(r.read_all(seal.record().encode())[0]) == seal
    rep = r.repair(fid, 3)
    assert r.read_repair(r.read_all(rep.encode())[0]) == (fid, 3)
    pc = r.piece(fid, 70_000, b"\x01" * 48)
    assert r.read_piece(r.read_all(pc.encode())[0]) == (fid, 70_000, b"\x01" * 48)
    for record in (seal.record(), rep, pc):
        assert record.counter == 0


def test_a_seal_with_bytes_past_it_is_malformed() -> None:
    fid = bytes(4)
    record = r.Record(r.Kind.SEAL, 0, r.Seal(fid, 2, 8, 2, 10).record().payload + b"\x00")
    with pytest.raises(r.Malformed):
        r.Seal.read(record)
    with pytest.raises(r.Malformed):
        r.read_repair(r.Record(r.Kind.REPAIR, 0, fid + b"\x00"))
