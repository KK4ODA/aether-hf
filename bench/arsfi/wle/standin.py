"""A stand-in for a VARA HF host port, for checking the window side of the trials with no
daemon and no channel running: it answers each command ``OK`` and a ``CONNECT`` with
``DISCONNECTED`` a second later. It sends no audio and keys nothing.

    python -I standin.py PORT [PORT ...]

Each PORT is a command port; the data port is PORT + 1.
"""

from __future__ import annotations

import contextlib
import socket
import sys
import threading
import time


def serve_data(port: int) -> None:
    server = socket.create_server(("127.0.0.1", port))
    while True:
        conn, _ = server.accept()
        threading.Thread(target=drain, args=(conn,), daemon=True).start()


def drain(conn: socket.socket) -> None:
    with contextlib.suppress(OSError):
        while conn.recv(4096):
            pass


def serve_commands(port: int) -> None:
    server = socket.create_server(("127.0.0.1", port))
    while True:
        conn, _ = server.accept()
        threading.Thread(target=answer, args=(conn,), daemon=True).start()


def answer(conn: socket.socket) -> None:
    with contextlib.suppress(OSError):
        commands(conn)


def commands(conn: socket.socket) -> None:
    buffer = b""
    while chunk := conn.recv(4096):
        buffer += chunk
        while b"\r" in buffer:
            line, buffer = buffer.split(b"\r", 1)
            command = line.decode("ascii", errors="replace").strip()
            if not command:
                continue
            if command.startswith("VERSION"):
                conn.sendall(b"VERSION Aether stand-in\r")
            else:
                conn.sendall(b"OK\r")
            if command.startswith("CONNECT"):
                time.sleep(1)
                conn.sendall(b"DISCONNECTED\r")


def main() -> None:
    for port in (int(p) for p in sys.argv[1:]):
        threading.Thread(target=serve_commands, args=(port,), daemon=True).start()
        threading.Thread(target=serve_data, args=(port + 1,), daemon=True).start()
    while True:
        time.sleep(3600)


if __name__ == "__main__":
    main()
