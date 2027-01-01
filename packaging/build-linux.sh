#!/usr/bin/env bash
# Builds the Linux app with the Blood toolchain and packages every release format.
# Set BLOOD_SRC to a Blood 0.0.28 source checkout (contains pkg/ui).
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
blood_src=${BLOOD_SRC:?Set BLOOD_SRC to a Blood source checkout}
out=${OUT_DIR:-$repo/dist/linux}
if [ ! -d "$blood_src/pkg/ui" ]; then
  echo "missing Blood source checkout: set BLOOD_SRC" >&2
  exit 1
fi
ui_manifest="$blood_src/pkg/ui/package.blood"
if [ ! -f "$ui_manifest" ]; then
  echo "missing UI package manifest: $ui_manifest" >&2
  exit 1
fi
ui_manifest_backup=$(mktemp)
cp "$ui_manifest" "$ui_manifest_backup"
restore_ui_manifest() {
  cp "$ui_manifest_backup" "$ui_manifest"
  rm -f "$ui_manifest_backup"
}
trap restore_ui_manifest EXIT
python3 - "$ui_manifest" <<'PY'
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
text = path.read_text()
old = 'ld_flags: ["-L/usr/local/lib", "-Wl,-rpath,/usr/local/lib"]'
new = 'ld_flags: ["-L/usr/local/lib"]'
if text.count(old) != 1:
    raise SystemExit(f"expected one Linux wgpu linker flag entry in {path}, found {text.count(old)}")
path.write_text(text.replace(old, new))
PY
mkdir -p "$blood_src/pkg/fme" "$blood_src/pkg/panel" "$blood_src/pkg/platform/windows" "$blood_src/pkg/platform/linux"
cp "$repo"/blood/*.blood "$blood_src/pkg/fme/"
cp "$repo"/panel/main.blood "$repo"/panel/tray_icon.blood "$repo"/panel/icon_data.blood "$repo"/panel/icons_data.blood "$blood_src/pkg/panel/"
cp "$repo"/platform/package.blood "$repo"/platform/platform.blood "$blood_src/pkg/platform/"
cp "$repo"/platform/windows/*.c "$blood_src/pkg/platform/windows/"
cp "$repo"/platform/linux/*.c "$blood_src/pkg/platform/linux/"
cat > "$blood_src/pkg/panel/package.blood" <<'EOF'
Package {
    name: "panel"
    version: "0.1.0"
    entry: "panel.main"
    caps: [.Env, .Stdio, .Fs, .Clock, .Process]
    deps: [
        Dep { name: "ui", source: .Path { path: "../ui" }, allow_ffi: true }
        Dep { name: "ui.app", source: .Path { path: "../ui/app" }, allow_ffi: true }
        Dep { name: "motion", source: .Path { path: "../motion" } }
        Dep { name: "fme", source: .Path { path: "../fme" }, caps: [.Env, .Fs, .Process] }
        Dep { name: "platform", source: .Path { path: "../platform" }, allow_ffi: true }
    ]
}
EOF
mkdir -p "$out"
real_cc=${BLOOD_CC:-${CC:-clang-19}}
cc_wrapper="$out/wgpu-clang"
cat > "$cc_wrapper" <<EOF
#!/bin/sh
exec "$real_cc" -Wl,-rpath,'\$ORIGIN/../lib/fix-my-embed' "\$@"
EOF
chmod 755 "$cc_wrapper"
export BLOOD_CC="$cc_wrapper"
bin=$(realpath -m "$out/fix-my-embed-linux-x86_64.bin")
(cd "$blood_src" && blood build panel.main --release -o "$bin")
bash "$repo/packaging/linux/make-extra.sh" "$out" "$bin"
