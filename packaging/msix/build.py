#!/usr/bin/env python3
"""Packs an already built wall-x.exe into an MSIX. Runs on any OS, needs only Python 3.

    python3 packaging/msix/build.py EXE OUTPUT.msix

The default identity is Microsoft's one for unsigned test packages. For the
Microsoft Store, pass the three values from Partner Center > Product identity:

    --name ... --publisher "CN=..." --publisher-name ...
"""
import argparse
import base64
import hashlib
import json
import zipfile
from pathlib import Path
from xml.sax.saxutils import escape, quoteattr

ROOT = Path(__file__).resolve().parents[2]
ICONS = ROOT / "src-tauri" / "icons"
LOGOS = ["StoreLogo.png", "Square44x44Logo.png", "Square71x71Logo.png", "Square150x150Logo.png"]
TEST_PUBLISHER = "CN=Wall-X Test, OID.2.25.311729368913984317654407730594956997722=1"
BLOCK = 64 * 1024

CONTENT_TYPES = b"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="exe" ContentType="application/x-msdownload"/><Default Extension="png" ContentType="image/png"/><Default Extension="xml" ContentType="application/vnd.ms-appx.manifest+xml"/><Override PartName="/AppxBlockMap.xml" ContentType="application/vnd.ms-appx.blockmap+xml"/></Types>"""


def block_map(files):
    """Hashes of every 64 KB of every file; Windows checks them on install."""
    out = ['<?xml version="1.0" encoding="UTF-8" standalone="no"?>\n'
           '<BlockMap xmlns="http://schemas.microsoft.com/appx/2010/blockmap" '
           'HashMethod="http://www.w3.org/2001/04/xmlenc#sha256">']
    for name, data in files:
        header = 30 + len(name.encode())  # size of the file's zip header
        out.append(f'<File Name={quoteattr(name.replace("/", chr(92)))} Size="{len(data)}" LfhSize="{header}">')
        for i in range(0, len(data), BLOCK):
            digest = base64.b64encode(hashlib.sha256(data[i:i + BLOCK]).digest()).decode()
            out.append(f'<Block Hash="{digest}"/>')
        out.append("</File>")
    out.append("</BlockMap>")
    return "".join(out).encode()


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("exe", type=Path)
    args.add_argument("output", type=Path)
    args.add_argument("--name", default="WallX.Test")
    args.add_argument("--publisher", default=TEST_PUBLISHER)
    args.add_argument("--publisher-name", default="Wall-X")
    args = args.parse_args()

    version = json.loads((ROOT / "src-tauri" / "tauri.conf.json").read_text())["version"]
    manifest = (Path(__file__).parent / "AppxManifest.xml").read_text()
    for key, value in {
        "NAME": args.name,
        "PUBLISHER": args.publisher,
        "PUBLISHER_NAME": args.publisher_name,
        "VERSION": f"{version}.0",  # the Store wants the fourth part to be 0
    }.items():
        manifest = manifest.replace("{{%s}}" % key, escape(value, {'"': "&quot;"}))

    files = [("wall-x.exe", args.exe.read_bytes())]
    files += [(f"Assets/{logo}", (ICONS / logo).read_bytes()) for logo in LOGOS]
    files.append(("AppxManifest.xml", manifest.encode()))

    args.output.parent.mkdir(parents=True, exist_ok=True)
    # Stored, not compressed: simple to hash block by block, and still small.
    with zipfile.ZipFile(args.output, "w", zipfile.ZIP_STORED) as package:
        for name, data in files + [("AppxBlockMap.xml", block_map(files)), ("[Content_Types].xml", CONTENT_TYPES)]:
            package.writestr(zipfile.ZipInfo(name), data)
    print(f"{args.output} ({args.output.stat().st_size / 1e6:.1f} MB)")


if __name__ == "__main__":
    main()
