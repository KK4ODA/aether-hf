"""Generate Aether Chat's cross-validation vectors for the Rust core (ADR-0154).

    python tools/make_chat_vectors.py [--out core/aether-chat/tests/data/chat_vectors.json]

The model (``aether_model.chat``) is the specification; ``core/aether-chat`` is its port. Every
value is exact: varints, records and their bytes, what each malformed input is refused as, the
typed payloads, and chat datagrams' bodies.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "model"))

from aether_model.chat import records as r


def record_json(record: r.Record) -> dict[str, Any]:
    return {
        "kind": record.kind,
        "counter": record.counter,
        "payload": list(record.payload),
        "precedence": record.precedence,
        "ack_asked": record.ack_asked,
        "refers": record.refers,
    }


def outcome(read: Any, data: bytes) -> str:
    try:
        read(data)
    except r.Incomplete:
        return "incomplete"
    except r.Malformed:
        return "malformed"
    return "ok"


def build() -> dict[str, Any]:
    varints = []
    for value, size in [
        (0, 3),
        (1, 3),
        (127, 3),
        (128, 3),
        (300, 2),
        (16383, 2),
        (16384, 3),
        (r.MAX_COUNTER, 3),
        (r.MAX_OFFSET, 5),
    ]:
        varints.append({"value": value, "max": size, "bytes": list(r.encode_varint(value, size))})
    bad_varints = []
    for raw, size in [
        (b"", 3),
        (b"\x80", 3),
        (b"\x80\x00", 3),
        (b"\xff\x80\x00", 3),
        (b"\x80\x80\x80\x01", 3),
        (b"\xff\xff\x01", 2),
    ]:
        bad_varints.append(
            {
                "bytes": list(raw),
                "max": size,
                "error": outcome(lambda d, s=size: r.decode_varint(d, 0, s), raw),
            }
        )

    data = bytes(range(256)) * 4
    offer = r.FileOffer(len(data), hashlib.sha256(data).digest(), "image/png", "Shelter map.png")
    samples = [
        r.Greeting(store=0xA1B2C3D4, have_up_to=0).record(),
        r.Greeting(
            store=1, have_up_to=40000, tactical="EOC", incident="Flood 3", exercise="SET 2026"
        ).record(),
        r.text(1, "Shelter 3 open, 40 cots"),
        r.text(200, "Need water ✓ ñ", precedence=r.Precedence.EMERGENCY, ack_asked=True),
        r.text(2, "re: cots", refers=1, precedence=r.Precedence.WELFARE),
        r.receipt(0),
        r.receipt(r.MAX_COUNTER),
        r.ack(3, 200, r.AckKind.WILL_DO, "en route"),
        r.ack(4, 1, r.AckKind.RECEIVED),
        r.form(5, bytes.fromhex("0123456789abcdef"), bytes([0xA2, 0x01, 0x61, 0x78, 0x02, 0x05])),
        offer.record(6, precedence=r.Precedence.PRIORITY),
        r.file_data(6, 0, data[:100]),
        r.file_data(6, 1 << 30, b"tail"),
        r.file_end(6, r.FileEnd.COMPLETE),
        r.file_want(6, 4096),
        r.file_end(6, r.FileEnd.REFUSED),
        r.status(7, r.Status.ON_ASSIGNMENT, "at Shelter 3"),
        r.checkin(8, r.CHECKIN_TRAFFIC | r.CHECKIN_PRIORITY_TRAFFIC, "two messages"),
        r.task(9, r.TaskState.ASSIGNED, "Relay count to EOC"),
        r.Record(14, 77, b"a later kind"),
        r.RollCall(("EOC", "KK4ODA-1", "W4TGA", "ND1J"), slot_ds=80, gap_ds=15).record(
            10, precedence=r.Precedence.PRIORITY
        ),
        r.receipt(10, refers=4),
        r.Record(15, 0, b""),
        r.text(r.MAX_COUNTER, "x" * 200),
    ]
    records = [{"record": record_json(s), "bytes": list(s.encode())} for s in samples]
    stream = b"".join(s.encode() for s in samples)

    refused_to_encode = [
        record_json(rec)
        for rec in [
            r.Record(r.Kind.TEXT, 0, b"x"),
            r.Record(r.Kind.RECEIPT, 3, b"\x00"),
            r.Record(r.Kind.GREETING, 1, b""),
            r.Record(r.Kind.FILE_DATA, 0, b"\x00"),
            r.Record(r.Kind.ACK, 1, b"\x01"),
            r.Record(r.Kind.TEXT, 1, b"x", refers=0),
            r.Record(r.Kind.TEXT, r.MAX_COUNTER + 1, b"x"),
            r.Record(r.Kind.TEXT, 1, b"x" * (r.MAX_LENGTH + 1)),
        ]
    ]
    for rec in refused_to_encode:
        try:
            r.Record(
                kind=rec["kind"],
                counter=rec["counter"],
                payload=bytes(rec["payload"]),
                precedence=rec["precedence"],
                ack_asked=rec["ack_asked"],
                refers=rec["refers"],
            ).encode()
        except ValueError:
            continue
        raise AssertionError(f"the model encoded {rec}")

    bad_records = []
    for raw in [
        b"",
        b"\x10",
        b"\x10\x01",
        b"\x10\x01\x05abc",
        b"\x10\x00\x01x",
        b"\x00\x01\x00",
        b"\x20\x05\x01\x00",
        b"\x30\x01\x01\x01",
        b"\x38\x01\x01\x00",
        b"\x18\x01\x01\x80",
        b"\x10\x80\x00\x01x",
        b"\x10\x01\x80\x80\x01",
        b"\x60\x00\x01\x00",
    ]:
        bad_records.append({"bytes": list(raw), "error": outcome(r.read_record, raw)})

    greetings = []
    for rec in samples[:2]:
        g = r.Greeting.read(rec)
        greetings.append(
            {
                "bytes": list(rec.encode()),
                "store": g.store,
                "have_up_to": g.have_up_to,
                "version": g.version,
                "tactical": g.tactical,
                "incident": g.incident,
                "exercise": g.exercise,
            }
        )
    with_unknown_item = r.Record(r.Kind.GREETING, 0, samples[1].payload + bytes([9, 3]) + b"new")
    g = r.Greeting.read(with_unknown_item)
    greetings.append(
        {
            "bytes": list(with_unknown_item.encode()),
            "store": g.store,
            "have_up_to": g.have_up_to,
            "version": g.version,
            "tactical": g.tactical,
            "incident": g.incident,
            "exercise": g.exercise,
        }
    )
    bad_greetings = []
    for payload in [
        b"\x01\x00\x00",
        b"\x01\x00\x00\x00\x01",
        b"\x01\x00\x00\x00\x01\x00\x01\x05ab",
    ]:
        rec = r.Record(r.Kind.GREETING, 0, payload)
        bad_greetings.append(
            {
                "bytes": list(rec.encode()),
                "error": outcome(lambda d: r.Greeting.read(r.read_record(d)[0]), rec.encode()),
            }
        )

    typed = {
        "text": [
            {"bytes": list(s.encode()), "words": r.read_text(s)}
            for s in samples
            if s.kind == r.Kind.TEXT
        ]
        + [
            {
                "bytes": list(r.Record(r.Kind.TEXT, 9, b"ok \xff\xfe end").encode()),
                "words": r.read_text(r.Record(r.Kind.TEXT, 9, b"ok \xff\xfe end")),
            }
        ],
        "receipt": [
            {"bytes": list(s.encode()), "up_to": r.read_receipt(s)}
            for s in samples
            if s.kind == r.Kind.RECEIPT
        ],
        "ack": [
            {"bytes": list(s.encode()), "ack": r.read_ack(s)[0], "comment": r.read_ack(s)[1]}
            for s in samples
            if s.kind == r.Kind.ACK
        ],
        "form": [
            {
                "bytes": list(s.encode()),
                "fingerprint": list(r.read_form(s)[0]),
                "values": list(r.read_form(s)[1]),
            }
            for s in samples
            if s.kind == r.Kind.FORM
        ],
        "file_offer": [
            {
                "bytes": list(s.encode()),
                "size": r.FileOffer.read(s).size,
                "sha256": list(r.FileOffer.read(s).sha256),
                "media_type": r.FileOffer.read(s).media_type,
                "name": r.FileOffer.read(s).name,
            }
            for s in samples
            if s.kind == r.Kind.FILE_OFFER
        ],
        "file_data": [
            {
                "bytes": list(s.encode()),
                "offset": r.read_file_data(s)[0],
                "chunk": list(r.read_file_data(s)[1]),
            }
            for s in samples
            if s.kind == r.Kind.FILE_DATA
        ],
        "file_end": [
            {"bytes": list(s.encode()), "why": r.read_file_end(s)}
            for s in samples
            if s.kind == r.Kind.FILE_END
        ],
        "coded": [
            {"bytes": list(s.encode()), "code": r.read_coded(s)[0], "words": r.read_coded(s)[1]}
            for s in samples
            if s.kind in (r.Kind.STATUS, r.Kind.CHECKIN, r.Kind.TASK)
        ],
        "roll_call": [
            {
                "bytes": list(s.encode()),
                "stations": list(r.RollCall.read(s).stations),
                "slot_ds": r.RollCall.read(s).slot_ds,
                "gap_ds": r.RollCall.read(s).gap_ds,
                "starts_s": [
                    r.RollCall.read(s).slot_start_s(c) for c in r.RollCall.read(s).stations
                ],
            }
            for s in samples
            if s.kind == r.Kind.ROLL_CALL
        ],
        "bad_roll_calls": [
            {
                "bytes": list(raw),
                "error": outcome(lambda d: r.RollCall.read(r.read_record(d)[0]), raw),
            }
            for raw in [
                r.Record(r.Kind.ROLL_CALL, 1, b"\x0f").encode(),
                r.Record(r.Kind.ROLL_CALL, 1, b"\x0f\x00\x03EOC").encode(),
                r.Record(r.Kind.ROLL_CALL, 1, b"\x0f\x50").encode(),
                r.Record(r.Kind.ROLL_CALL, 1, b"\x0f\x50\x05EOC").encode(),
                r.Record(r.Kind.ROLL_CALL, 1, b"\x0f\x50\x00").encode(),
                r.Record(r.Kind.ROLL_CALL, 1, b"\x0f\x50\x0bABCDEFGHIJK").encode(),
                r.Record(r.Kind.ROLL_CALL, 1, b"\x0f\x50\x02\xc3\xa9").encode(),
            ]
        ],
    }

    datagrams = []
    for d in [
        r.ChatDatagram(store=99, records=(samples[2], samples[15])),
        r.ChatDatagram(store=0xFFFFFFFF, records=(samples[3],), to="kk4oda-1"),
        r.ChatDatagram(store=5, records=(samples[5], samples[7], samples[17]), to="WD5EMA"),
    ]:
        decoded = r.ChatDatagram.decode(d.encode())
        datagrams.append(
            {
                "bytes": list(d.encode()),
                "store": decoded.store,
                "to": decoded.to,
                "records": [record_json(x) for x in decoded.records],
            }
        )
    bad_datagrams = []
    for raw in [
        b"",
        bytes([11]) + b"ABCDEFGHIJK" + b"\x00\x00\x00\x01" + samples[2].encode(),
        bytes([2]) + b"AB\x00\x00",
        bytes([0]) + b"\x00\x00\x00\x01",
        bytes([0]) + b"\x00\x00\x00\x01" + samples[0].encode(),
        bytes([0]) + b"\x00\x00\x00\x01" + samples[2].encode()[:-1],
        bytes([1]) + b"\xc3" + b"\x00\x00\x00\x01" + samples[2].encode(),
    ]:
        bad_datagrams.append({"bytes": list(raw), "error": outcome(r.ChatDatagram.decode, raw)})

    return {
        "version": r.VERSION,
        "frame_type": r.FRAME_TYPE,
        "limits": {
            "max_counter": r.MAX_COUNTER,
            "max_length": r.MAX_LENGTH,
            "max_offset": r.MAX_OFFSET,
            "max_to": r.MAX_TO,
        },
        "varints": varints,
        "bad_varints": bad_varints,
        "records": records,
        "stream": list(stream),
        "refused_to_encode": refused_to_encode,
        "bad_records": bad_records,
        "greetings": greetings,
        "bad_greetings": bad_greetings,
        "typed": typed,
        "datagrams": datagrams,
        "bad_datagrams": bad_datagrams,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--out",
        type=Path,
        default=Path(__file__).resolve().parents[1]
        / "core/aether-chat/tests/data/chat_vectors.json",
    )
    args = parser.parse_args()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    # UTF-8 whatever the system's code page: the vectors hold ✓ and other text (Windows' cp1252
    # could not write them)
    text = json.dumps(build(), separators=(",", ":"), ensure_ascii=False) + "\n"
    args.out.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {args.out}")


if __name__ == "__main__":
    main()
