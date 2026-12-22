#!/usr/bin/env bash
# Regenerates assets/icon.ico and assets/fix-my-embed.res.o (Explorer icon + version info).
# build.rs links the object into the Windows exe, so building needs no resource compiler.
# Needs: x86_64-w64-mingw32-windres (binutils-mingw-w64-x86-64) and python3 with Pillow.
set -euo pipefail
cd "$(dirname "$0")/../.."
python3 - <<'PY'
from PIL import Image
im = Image.open('assets/icon.png').convert('RGBA')
sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
im.save('assets/icon.ico', format='ICO', sizes=sizes)
PY
cd assets
x86_64-w64-mingw32-windres --preprocessor=/usr/bin/cpp -i fix-my-embed.rc -o fix-my-embed.res.o -O coff
