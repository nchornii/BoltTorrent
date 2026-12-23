#!/usr/bin/env python3
"""A mouse for the desktops of tools/linux/desktop.sh: sway and labwc take it as one plugged in (wlr-virtual-pointer).
It lives as long as its standard input and reads a command a line:

    move 120 45      to this place of the screen (its size stands in the arguments)
    press left       left, right or middle, down
    release left     and up

    pointer.py <width> <height>
"""
import os
import socket
import struct
import sys
import time

BUTTONS = {"left": 0x110, "right": 0x111, "middle": 0x112}
W, H = int(sys.argv[1]), int(sys.argv[2])

wire = socket.socket(socket.AF_UNIX)
wire.connect(os.path.join(os.environ["XDG_RUNTIME_DIR"], os.environ["WAYLAND_DISPLAY"]))
REGISTRY, SYNC, MANAGER, POINTER = 2, 3, 4, 5


def send(obj, opcode, *args):
    body = b""
    for a in args:
        if isinstance(a, bytes):
            a += b"\0"
            body += struct.pack("=I", len(a)) + a + b"\0" * (-len(a) % 4)
        else:
            body += struct.pack("=I", a & 0xFFFFFFFF)
    wire.sendall(struct.pack("=II", obj, (len(body) + 8) << 16 | opcode) + body)


def read(n):
    got = b""
    while len(got) < n:
        more = wire.recv(n - len(got))
        if not more:
            sys.exit("pointer.py: the desktop went away")
        got += more
    return got


send(1, 1, REGISTRY)
send(1, 0, SYNC)
names = {}
while True:
    obj, rest = struct.unpack("=II", read(8))
    body = read((rest >> 16) - 8)
    if obj == REGISTRY and rest & 0xFFFF == 0:
        name, length = struct.unpack_from("=II", body)
        names[body[8:8 + length - 1].decode()] = name
    elif obj == SYNC:
        break
KIND = "zwlr_virtual_pointer_manager_v1"
if KIND not in names:
    sys.exit("pointer.py: this desktop takes no such mouse")
send(REGISTRY, 0, names[KIND], KIND.encode(), 1, MANAGER)
send(MANAGER, 0, 0, POINTER)


def now():
    return int(time.monotonic() * 1000)


for line in sys.stdin:
    what, *args = line.split()
    if what == "move":
        send(POINTER, 1, now(), int(float(args[0])), int(float(args[1])), W, H)
    else:
        send(POINTER, 2, now(), BUTTONS[args[0]], int(what == "press"))
    send(POINTER, 4)
