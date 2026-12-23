#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
key=${FME_SIGNING_KEY:?Set FME_SIGNING_KEY to the private Minisign key path}
python3 - <<'PY'
from pathlib import Path
import hashlib
import json
import re
import sys

version_src = Path("blood/updates.blood").read_text()
v = re.search(r'CURRENT_VERSION:\s*str\s*=\s*"(\d+\.\d+\.\d+)"', version_src)
if not v:
    raise SystemExit("Expected CURRENT_VERSION in blood/updates.blood")
version = v[1]
panel = re.search(r'version:\s*"(\d+\.\d+\.\d+)"', Path("panel/package.blood").read_text())
if not panel or panel[1] != version:
    raise SystemExit("panel/package.blood version must match blood/updates.blood")
pkgbuild = Path("packaging/arch/PKGBUILD").read_text()
if not re.search(r'^pkgver=' + re.escape(version) + r'$', pkgbuild, re.M):
    raise SystemExit("packaging/arch/PKGBUILD pkgver must match blood/updates.blood")
dist = Path("dist")
linux = dist / "linux"
files = [
    dist / "windows/fix-my-embed.exe",
    linux / "fix-my-embed-linux-x86_64.AppImage",
    linux / "fix-my-embed-linux-x86_64.bin",
    linux / f"fix-my-embed_{version}_amd64.deb",
    linux / f"fix-my-embed-{version}-1-x86_64.pkg.tar.zst",
]
hashes = {}
for path in files:
    if not 0 < path.stat().st_size <= 64 * 1024 * 1024:
        raise SystemExit(f"Invalid size: {path}")
    hashes[path.name] = hashlib.sha256(path.read_bytes()).hexdigest()
(dist / "updates.json").write_text(json.dumps({"version": version, "sha256": hashes}, indent=2) + "\n")
print(f"Release tag: v{version}")
PY
minisign -S -s "$key" -m dist/updates.json
minisign -V -p docs/updates.pub -m dist/updates.json
