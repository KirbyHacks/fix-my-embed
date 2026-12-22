#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
key=${FME_SIGNING_KEY:?Set FME_SIGNING_KEY to the private Minisign key path}
python3 - <<'PY'
from pathlib import Path
import hashlib
import json
import re

v = re.search(r'^version = "(\d+\.\d+\.\d+)"$', Path("Cargo.toml").read_text(), re.M)
if not v:
    raise SystemExit("Expected a stable Cargo version")
version = v[1]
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