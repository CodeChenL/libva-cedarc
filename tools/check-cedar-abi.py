#!/usr/bin/env python3
"""Validate anchor SDK inputs and ELF outputs. Never builds or loads code."""

import argparse
import os
import re
import stat
import subprocess
from collections import Counter
from pathlib import Path


COMMON_EXPORTS = {
    "FbmDestroy", "FbmRequestBuffer", "FbmReturnBuffer", "cc_fbm_bind", "cc_fbm_scope",
}
VP8_EXPORTS = {"cc_fbm_bind_vp8_v1", "vp8_ve_isr"}
PLATFORM_LIBS = {
    "libc.so.6", "libm.so.6", "libdl.so.2", "libpthread.so.0", "librt.so.1",
    "ld-linux-aarch64.so.1",
}


def readelf(tool, *args):
    return subprocess.check_output(
        [tool, *map(str, args)], text=True, env={**os.environ, "LC_ALL": "C"}
    )


def manifest(path):
    rows = re.findall(r'^[ \t]*X\("(lib[A-Za-z0-9_.-]+\.so)"\)', path.read_text(), re.M)
    if len(rows) != 9 or len(set(rows)) != 9:
        raise ValueError("invalid matched HEVC SDK manifest")
    return rows


def symbols(tool, path):
    defined, undefined = set(), set()
    for line in readelf(tool, "--dyn-syms", "-W", path).splitlines():
        fields = line.split()
        if len(fields) >= 8 and re.fullmatch(r"\d+:", fields[0]):
            if fields[6] == "UND":
                undefined.add(fields[7])
            elif fields[4] != "LOCAL":
                defined.add(fields[7])
    return defined, undefined


def dynamic_tags(output, tag):
    return re.findall(r"\(" + tag + r"\)[^\n]*\[([^\]]+)\]", output)


def dynamic(tool, path, tag):
    return dynamic_tags(readelf(tool, "-dW", path), tag)


def check_inputs(a, matched):
    plugin = a.sdk / a.plugin
    if matched:
        if not re.fullmatch(r"/[A-Za-z0-9_./+-]+", str(a.sdk)):
            raise ValueError("matched SDK path must be a plain absolute directory")
        allowed = set(matched) | PLATFORM_LIBS
        for name in matched:
            path = a.sdk / name
            if not stat.S_ISREG(path.lstat().st_mode):
                raise ValueError(f"{path}: expected a regular SDK library")
            tags = readelf(a.readelf, "-dW", path)
            if dynamic_tags(tags, "SONAME") != [name]:
                raise ValueError(f"{path}: unexpected SONAME")
            if (set(dynamic_tags(tags, "NEEDED")) - allowed
                    or re.search(r"\((FILTER|AUXILIARY|DEPAUDIT|AUDIT)\)", tags)):
                raise ValueError(f"{path}: unexpected loader dependency")

    defined, undefined = symbols(a.readelf, plugin)
    if "CedarPluginVDInit" not in defined or not {
        "FbmRequestBuffer", "FbmReturnBuffer",
    } <= undefined:
        raise ValueError(f"{plugin}: missing decoder registration or FBM imports")

    if a.codec == "vp8":
        reloc = readelf(a.readelf, "-rW", plugin)
        if not re.search(r"R_AARCH64_JUMP_SLOT .* vp8_ve_isr \+ 0$", reloc, re.M):
            raise ValueError(f"{plugin}: missing VP8 ISR jump-slot relocation")
    if a.codec == "mpeg4":
        helper = "libawmpeg4base.so"
        defined, undefined = symbols(a.readelf, a.sdk / helper)
        if (helper not in dynamic(a.readelf, plugin, "NEEDED")
                or "CedarPluginVDInit" in defined or "VDecoderRegister" in undefined):
            raise ValueError(f"{plugin}: expected a non-registering MPEG-4 helper")


def check_output(a, matched):
    elf = a.elf
    needed = dynamic(a.readelf, elf, "NEEDED")
    expected = list(matched) if matched else [a.plugin, "libvdecoder.so", "libfbm.so"]
    if Counter(needed) != Counter(expected):
        raise ValueError(f"{a.soname}: unexpected DT_NEEDED: {needed}")
    exports, _ = symbols(a.readelf, elf)
    expected_exports = COMMON_EXPORTS | (VP8_EXPORTS if a.codec == "vp8" else set())
    if exports != expected_exports:
        raise ValueError(f"{a.soname}: unexpected dynamic exports: {sorted(exports)}")
    if dynamic(a.readelf, elf, "SONAME") != [a.soname]:
        raise ValueError(f"{a.soname}: unexpected SONAME")
    rpath = [str(a.sdk)] if matched else []
    if dynamic(a.readelf, elf, "RPATH") != rpath or dynamic(a.readelf, elf, "RUNPATH"):
        raise ValueError(f"{a.soname}: unexpected loader search paths")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--readelf", required=True)
    p.add_argument("--codec", required=True)
    p.add_argument("--sdk", required=True, type=Path)
    p.add_argument("--plugin", required=True)
    p.add_argument("--soname", required=True)
    p.add_argument("--manifest", type=Path)
    p.add_argument("--elf", type=Path, help="validate the finished ELF instead of the SDK")
    a = p.parse_args()
    try:
        matched = manifest(a.manifest) if a.manifest else ()
        if a.elf:
            check_output(a, matched)
        else:
            check_inputs(a, matched)
    except (OSError, ValueError, subprocess.CalledProcessError) as err:
        p.exit(1, f"{err}\n")


if __name__ == "__main__":
    main()
