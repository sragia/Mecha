#!/usr/bin/env python3
"""Builds icon.icns, icon.ico and icon-256.rgba from icon.svg. Needs macOS (sips, iconutil)."""
import pathlib, struct, subprocess, tempfile, zlib
here = pathlib.Path(__file__).parent
svg = (here/"icon.svg").read_text()

def sh(*a): subprocess.run([str(x) for x in a], check=True, stdout=subprocess.DEVNULL)
def png(src, size, out): sh("sips", "-s", "format", "png", "-z", size, size, src, "--out", out)

def rgba(path):
    """Decode an 8-bit RGBA, non-interlaced PNG."""
    d, i, idat = path.read_bytes(), 8, b""
    while i < len(d):
        n, kind = struct.unpack(">I4s", d[i:i+8]); body = d[i+8:i+8+n]; i += n+12
        if kind == b"IHDR": w, h, depth, color, _, _, lace = struct.unpack(">IIBBBBB", body)
        if kind == b"IDAT": idat += body
    assert (depth, color, lace) == (8, 6, 0), (depth, color, lace)
    raw, stride, out, prev = zlib.decompress(idat), w*4, bytearray(), bytearray(w*4)
    for y in range(h):
        f, line = raw[y*(stride+1)], bytearray(raw[y*(stride+1)+1:(y+1)*(stride+1)])
        for x in range(stride):
            a = line[x-4] if x > 3 else 0; b = prev[x]; c = prev[x-4] if x > 3 else 0
            p = a+b-c; pa, pb, pc = abs(p-a), abs(p-b), abs(p-c)
            line[x] = (line[x] + (0, a, b, (a+b)//2, a if pa <= pb and pa <= pc else b if pb <= pc else c)[f]) & 255
        out += line; prev = line
    return w, h, bytes(out)

with tempfile.TemporaryDirectory() as t:
    t = pathlib.Path(t); iconset = t/"icon.iconset"; iconset.mkdir()
    png(here/"icon.svg", 1024, here/"icon.png")
    for s in (16, 32, 128, 256, 512):
        png(here/"icon.png", s, iconset/f"icon_{s}x{s}.png"); png(here/"icon.png", s*2, iconset/f"icon_{s}x{s}@2x.png")
    sh("iconutil", "-c", "icns", iconset, "-o", here/"icon.icns")
    tight = t/"tight.svg"; tight.write_text(svg.replace('viewBox="0 0 1024 1024"', 'viewBox="92 92 840 840"'))
    big = t/"tight.png"; png(tight, 1024, big)
    sizes, images = (16, 24, 32, 48, 64, 128, 256), []
    for s in sizes:
        png(big, s, t/f"{s}.png"); images.append((t/f"{s}.png").read_bytes())
    off, head, body = 6+16*len(sizes), struct.pack("<HHH", 0, 1, len(sizes)), b""
    for s, im in zip(sizes, images):
        head += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(im), off+len(body)); body += im
    (here/"icon.ico").write_bytes(head+body)
    w, h, px = rgba(t/"256.png"); assert (w, h) == (256, 256)
    (here/"icon-256.rgba").write_bytes(px)
    print("corner alpha", px[3], "centre", tuple(px[(128*256+128)*4:][:4]))
