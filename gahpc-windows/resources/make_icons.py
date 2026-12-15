#!/usr/bin/env python3
"""Regenerate the two 16x16 32bpp tray icons without external libraries."""

import math
import os
import struct


def make_ico(path, outer_rgb, inner_rgb=None, inner_radius=0.0):
    w = h = 16
    radius = 7.4
    pixels = []
    for y in range(h):
        row = []
        for x in range(w):
            dx, dy = x - 7.5, y - 7.5
            distance = math.sqrt(dx * dx + dy * dy)
            alpha = int(max(0.0, min(1.0, radius - distance + 0.5)) * 255)
            rgb = inner_rgb if inner_rgb and distance < inner_radius else outer_rgb
            row.append((rgb[2], rgb[1], rgb[0], alpha))  # BGRA, bottom-up later
        pixels.append(row)

    xor = bytearray()
    for y in range(h - 1, -1, -1):
        for x in range(w):
            xor.extend(pixels[y][x])
    and_mask = bytes(h * 4)  # 16 bits per row, padded to a 4-byte boundary

    dib = struct.pack(
        "<IiiHHIIiiII",
        40, w, h * 2, 1, 32, 0, len(xor) + len(and_mask), 0, 0, 0, 0,
    )
    image = dib + bytes(xor) + and_mask
    entry = struct.pack("<BBBBHHII", w, h, 0, 0, 1, 32, len(image), 22)
    header = struct.pack("<HHH", 0, 1, 1)
    with open(path, "wb") as handle:
        handle.write(header + entry + image)


if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(__file__))
    make_ico(
        os.path.join(here, "tray_running.ico"),
        (46, 200, 107),
        (255, 255, 255),
        inner_radius=2.6,
    )
    make_ico(os.path.join(here, "tray_stopped.ico"), (158, 158, 158))
    print("wrote tray_running.ico and tray_stopped.ico")
