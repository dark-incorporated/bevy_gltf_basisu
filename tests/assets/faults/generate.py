#!/usr/bin/env python3
"""Writes the C2 fixtures: one tiny GLB per rule of `bevy_gltf_basisu`, and two that load.

    python3 generate.py --ktx PATH/TO/ktx --out .

Python 3 standard library only, and the KTX-Software `ktx` command pinned in `PINS.txt`, which the script checks
before it writes anything. The same pins give the same bytes: the weave is integer arithmetic, the PNGs are
written with stored (uncompressed) deflate blocks, and `ktx create` is given the flags golem_mcp's encoder uses
(`golem_mcp/ktx2_encode.py`: UASTC quality 2, Zstandard 19, 8 threads), which gave identical level bytes on
Linux x86_64 and macOS arm64. Each fixture's sha256 is in `PINS.txt`, and in `tests/faults.rs`, which pins it
again, so a changed fixture fails a test before it is used.

Every fixture is a one-triangle glTF with a 32 x 32 texture (62 x 62 for one) in `baseColorTexture` or
`normalTexture`, a PNG fallback, and the KTX2 file under `KHR_texture_basisu`. A fixture differs from
`valid_colour.glb` or `valid_data.glb` in exactly one thing, the one its name says.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

KTX_VERSION_LINE = "ktx version: v4.4.2"
SIDE_PX = 32
UASTC_QUALITY = 2
ZSTD_LEVEL = 19
THREADS = 8

KTX2_MIME = "image/ktx2"
HEADER_LAYER_COUNT_AT = 12 + 4 * 6  # identifier, then vkFormat, typeSize, width, height, depth, layers
HEADER_SCHEME_AT = 12 + 4 * 8


# ---- pixels and PNG ---------------------------------------------------------------------------------------


def weave(side: int) -> list[bytes]:
    """Rows of a small woven pattern, RGB, deterministic integer arithmetic."""
    rows = []
    for y in range(side):
        row = bytearray()
        for x in range(side):
            over = ((x // 2) + (y // 2)) % 2
            warp = 90 + 60 * (x % 4 == 0) + 40 * over
            weft = 70 + 50 * (y % 4 == 0) + 60 * (1 - over)
            row += bytes((min(warp, 255), min(weft, 255), (x * 5 + y * 3) % 200 + 20))
        rows.append(bytes(row))
    return rows


def halve(rows: list[bytes]) -> list[bytes]:
    """The next mip level: the mean of each 2 x 2 block, rounded half up, the last row or column kept if odd."""
    side = len(rows)
    out = max(side // 2, 1)
    result = []
    for y in range(out):
        y0, y1 = 2 * y, min(2 * y + 1, side - 1)
        row = bytearray()
        for x in range(out):
            x0, x1 = 2 * x, min(2 * x + 1, side - 1)
            for c in range(3):
                total = rows[y0][3 * x0 + c] + rows[y0][3 * x1 + c] + rows[y1][3 * x0 + c] + rows[y1][3 * x1 + c]
                row.append((total + 2) // 4)
        result.append(bytes(row))
    return result


def chain(side: int, levels: int) -> list[list[bytes]]:
    rows = weave(side)
    out = [rows]
    while len(out) < levels:
        rows = halve(rows)
        out.append(rows)
    return out


def png(rows: list[bytes]) -> bytes:
    """An 8-bit RGB PNG, deflate in stored blocks so the bytes do not depend on the zlib build."""
    side = len(rows)
    raw = b"".join(b"\x00" + row for row in rows)
    blocks = []
    for start in range(0, len(raw), 65535):
        piece = raw[start : start + 65535]
        last = start + 65535 >= len(raw)
        blocks.append(struct.pack("<BHH", int(last), len(piece), len(piece) ^ 0xFFFF) + piece)
    stream = b"\x78\x01" + b"".join(blocks) + struct.pack(">I", zlib.adler32(raw))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", len(rows[0]) // 3, side, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", stream) + chunk(b"IEND", b"")


# ---- KTX2 -------------------------------------------------------------------------------------------------


def ktx_create(ktx: str, levels: list[list[bytes]], *, srgb: bool, mode: str) -> bytes:
    """One KTX2 file by `ktx create`: `mode` is `uastc` (golem's encoder), `etc1s` or `raw` (RGBA8, no Basis)."""
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work)
        sources = []
        for number, rows in enumerate(levels):
            path = folder / f"{number}.png"
            path.write_bytes(png(rows))
            sources.append(str(path))
        out = folder / "out.ktx2"
        transfer = "srgb" if srgb else "linear"
        command = [ktx, "create", "--assign-tf", transfer, *([] if srgb else ["--assign-primaries", "none"])]
        command += ["--levels", str(len(levels))]
        if mode == "uastc":
            command += ["--format", "R8G8B8_SRGB" if srgb else "R8G8B8_UNORM"]
            command += ["--encode", "uastc", "--uastc-quality", str(UASTC_QUALITY), "--zstd", str(ZSTD_LEVEL)]
        elif mode == "etc1s":
            command += ["--format", "R8G8B8_SRGB" if srgb else "R8G8B8_UNORM", "--encode", "basis-lz"]
        elif mode == "raw":
            command += ["--format", "R8G8B8_SRGB" if srgb else "R8G8B8_UNORM"]
        else:
            raise SystemExit(f"unknown mode {mode}")
        command += ["--threads", str(THREADS), *sources, str(out)]
        run = subprocess.run(command, capture_output=True, text=True)
        if run.returncode != 0:
            raise SystemExit(f"ktx create failed: {run.stderr or run.stdout}")
        return out.read_bytes()


def with_u32(data: bytes, at: int, value: int) -> bytes:
    return data[:at] + struct.pack("<I", value) + data[at + 4 :]


LEVEL_INDEX_AT = 80  # the 12-byte identifier, the 36-byte header, the 32-byte index; then 24 bytes per level


def level_entry(data: bytes, level: int) -> tuple[int, int, int]:
    """(byteOffset, byteLength, uncompressedByteLength) of one level."""
    return struct.unpack_from("<3Q", data, LEVEL_INDEX_AT + 24 * level)


def with_level_entry(data: bytes, level: int, entry: tuple[int, int, int]) -> bytes:
    at = LEVEL_INDEX_AT + 24 * level
    return data[:at] + struct.pack("<3Q", *entry) + data[at + 24 :]


def with_level_bytes_overwritten(data: bytes, level: int, byte: int) -> bytes:
    offset, length, _ = level_entry(data, level)
    return data[:offset] + bytes([byte]) * length + data[offset + length :]


def with_level_pointing_at_another(data: bytes, level: int, other: int) -> bytes:
    """Level `level` keeps the size it claims, but its index entry points at `other`'s bytes."""
    offset, length, _ = level_entry(data, other)
    _, _, claimed = level_entry(data, level)
    return with_level_entry(data, level, (offset, length, claimed))


# ---- GLB --------------------------------------------------------------------------------------------------


def pad4(data: bytes) -> bytes:
    return data + b"\x00" * (-len(data) % 4)


def glb(
    png_bytes: bytes,
    ktx2_bytes: bytes,
    *,
    slot: str,
    source=None,
    ktx2_image: dict | None = None,
    ktx2_in_data_uri_buffer: bool = False,
    ktx2_view_past_the_chunk: bool = False,
    second_normal_ktx2: bytes | None = None,
) -> bytes:
    """A one-triangle GLB. `slot` is `base_color` or `normal`. The keyword arguments break one thing each, or add
    a second texture (index 1, in the normal slot) with its own KTX2 file."""
    positions = struct.pack("<9f", 0, 0, 0, 1, 0, 0, 0, 1, 0)
    uvs = struct.pack("<6f", 0, 0, 1, 0, 0, 1)
    blob = b""
    views = []

    def add(data: bytes) -> int:
        nonlocal blob
        views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data)})
        blob += pad4(data)
        return len(views) - 1

    add(positions)
    add(uvs)
    png_view = add(png_bytes)
    buffers = [{}]  # sized below
    if ktx2_in_data_uri_buffer:
        uri = "data:application/octet-stream;base64," + base64.b64encode(ktx2_bytes).decode()
        buffers.append({"byteLength": len(ktx2_bytes), "uri": uri})
        views.append({"buffer": 1, "byteOffset": 0, "byteLength": len(ktx2_bytes)})
        ktx2_view_index = len(views) - 1
    else:
        ktx2_view_index = add(ktx2_bytes)
        if ktx2_view_past_the_chunk:
            views[ktx2_view_index]["byteOffset"] = len(blob) + 256  # starts past the end of the chunk
    second_view = add(second_normal_ktx2) if second_normal_ktx2 is not None else None
    buffers[0] = {"byteLength": len(blob)}
    image = {"bufferView": ktx2_view_index, "mimeType": KTX2_MIME}
    image.update(ktx2_image or {})
    if "uri" in image:
        del image["bufferView"]
    texture_ref = {"index": 0}
    material = (
        {"pbrMetallicRoughness": {"baseColorTexture": texture_ref}}
        if slot == "base_color"
        else {"normalTexture": texture_ref}
    )
    textures = [{"source": 0, "extensions": {"KHR_texture_basisu": {"source": 1 if source is None else source}}}]
    images = [{"bufferView": png_view, "mimeType": "image/png"}, image]
    if second_view is not None:
        material["normalTexture"] = {"index": 1}
        images.append({"bufferView": second_view, "mimeType": KTX2_MIME})
        textures.append({"source": 0, "extensions": {"KHR_texture_basisu": {"source": len(images) - 1}}})
    document = {
        "asset": {"version": "2.0", "generator": "bevy_gltf_basisu tests/assets/faults/generate.py"},
        "extensionsUsed": ["KHR_texture_basisu"],
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "TEXCOORD_0": 1}, "material": 0}]}],
        "materials": [material],
        "textures": textures,
        "images": images,
        "buffers": buffers,
        "bufferViews": views,
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0]},
            {"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2"},
        ],
    }
    raw = json.dumps(document, separators=(",", ":"), sort_keys=True).encode()
    raw += b" " * (-len(raw) % 4)
    body = struct.pack("<II", len(raw), 0x4E4F534A) + raw + struct.pack("<II", len(blob), 0x004E4942) + blob
    return struct.pack("<III", 0x46546C67, 2, 12 + len(body)) + body


# ---- the fixtures -----------------------------------------------------------------------------------------


def fixtures(ktx: str) -> dict[str, bytes]:
    full = chain(SIDE_PX, SIDE_PX.bit_length())  # 32, 16, 8, 4, 2, 1: a full chain of 6 levels
    fallback = png(full[0])
    colour = ktx_create(ktx, full, srgb=True, mode="uastc")
    data = ktx_create(ktx, full, srgb=False, mode="uastc")
    out = {
        "valid_colour": glb(fallback, colour, slot="base_color"),
        "valid_data": glb(fallback, data, slot="normal"),
        # one texture refused, the other not: the second texture is a data (normal) texture with a short chain
        "one_of_two_refused": glb(
            fallback, colour, slot="base_color", second_normal_ktx2=ktx_create(ktx, full[:3], srgb=False, mode="uastc")
        ),
        # the glTF structure rules
        "source_not_an_index": glb(fallback, colour, slot="base_color", source="one"),
        "no_such_image": glb(fallback, colour, slot="base_color", source=7),
        "image_is_a_data_uri": glb(
            fallback,
            colour,
            slot="base_color",
            ktx2_image={"uri": "data:image/ktx2;base64," + base64.b64encode(colour).decode()},
        ),
        "view_in_another_buffer": glb(fallback, colour, slot="base_color", ktx2_in_data_uri_buffer=True),
        "view_past_the_chunk": glb(fallback, colour, slot="base_color", ktx2_view_past_the_chunk=True),
        "image_is_png_typed": glb(fallback, colour, slot="base_color", ktx2_image={"mimeType": "image/png"}),
        # the KTX2 file's own rules
        "not_a_ktx2_file": glb(fallback, b"this is not a KTX2 file, only text padded out to a header's size" * 3, slot="base_color"),
        "not_uastc_etc1s": glb(fallback, ktx_create(ktx, full, srgb=True, mode="etc1s"), slot="base_color"),
        "not_uastc_raw_rgb": glb(fallback, ktx_create(ktx, full, srgb=True, mode="raw"), slot="base_color"),
        "not_uastc_basislz": glb(fallback, with_u32(colour, HEADER_SCHEME_AT, 1), slot="base_color"),
        "not_two_dimensional": glb(fallback, with_u32(colour, HEADER_LAYER_COUNT_AT, 2), slot="base_color"),
        "side_not_a_multiple_of_four": glb(
            fallback, ktx_create(ktx, chain(62, 6), srgb=True, mode="uastc"), slot="base_color"
        ),
        "chain_not_full": glb(fallback, ktx_create(ktx, full[:3], srgb=True, mode="uastc"), slot="base_color"),
        # the file against the slot that uses it
        "srgb_file_in_a_data_slot": glb(fallback, colour, slot="normal"),
        "linear_file_in_a_colour_slot": glb(fallback, data, slot="base_color"),
        # the level sizes the file claims, against the bytes it has (the scheme says none; the data is Zstandard)
        "level_size_wrong": glb(fallback, with_u32(colour, HEADER_SCHEME_AT, 0), slot="base_color"),
        # every claim holds; the payload does not. Bevy's transcoder returns an error on the first and panics on
        # the second (its slice for level 0 is longer than what the Zstandard frame decodes to)
        "payload_is_not_zstd": glb(fallback, with_level_bytes_overwritten(colour, 0, 0x55), slot="base_color"),
        "payload_decodes_short": glb(fallback, with_level_pointing_at_another(colour, 0, 1), slot="base_color"),
    }
    return out


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--ktx", required=True, help="the pinned `ktx` executable")
    parser.add_argument("--out", default=".", help="where to write the .glb files and PINS.txt")
    args = parser.parse_args()
    said = subprocess.run([args.ktx, "--version"], capture_output=True, text=True).stdout.strip()
    if said != KTX_VERSION_LINE:
        sys.exit(f"{args.ktx} says {said!r}; the pins need {KTX_VERSION_LINE!r}")
    out = Path(args.out)
    lines = [f"ktx: {KTX_VERSION_LINE}", f"side: {SIDE_PX}", f"uastc quality {UASTC_QUALITY}, zstd {ZSTD_LEVEL}, threads {THREADS}", ""]
    for name, data in sorted(fixtures(args.ktx).items()):
        (out / f"{name}.glb").write_bytes(data)
        lines.append(f"{hashlib.sha256(data).hexdigest()}  {len(data):6d}  {name}.glb")
    (out / "PINS.txt").write_text("\n".join(lines) + "\n")
    print("\n".join(lines))


if __name__ == "__main__":
    main()
