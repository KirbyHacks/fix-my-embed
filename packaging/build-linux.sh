#!/usr/bin/env bash
# Builds the Linux app with the Blood toolchain and packages every release format.
# Set BLOOD_SRC to a Blood 0.0.25 source checkout (contains pkg/ui).
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
blood_src=${BLOOD_SRC:?Set BLOOD_SRC to a Blood source checkout}
out=${OUT_DIR:-$repo/dist/linux}
if [ ! -d "$blood_src/pkg/ui" ]; then
  echo "missing Blood source checkout: set BLOOD_SRC" >&2
  exit 1
fi
mkdir -p "$blood_src/pkg/fme" "$blood_src/pkg/panel" "$blood_src/pkg/platform/windows" "$blood_src/pkg/platform/linux"
cp "$repo"/blood/*.blood "$blood_src/pkg/fme/"
cp "$repo"/panel/main.blood "$repo"/panel/tray_icon.blood "$repo"/panel/icon_data.blood "$repo"/panel/icons_data.blood "$blood_src/pkg/panel/"
cp "$repo"/platform/package.blood "$repo"/platform/platform.blood "$blood_src/pkg/platform/"
cp "$repo"/platform/windows/*.c "$blood_src/pkg/platform/windows/"
cp "$repo"/platform/linux/*.c "$blood_src/pkg/platform/linux/"
if [ ! -d "$blood_src/pkg/ui/win" ]; then
  echo "missing Blood source checkout pkg/ui/win: set BLOOD_SRC" >&2
  exit 1
fi
cp "$repo"/packaging/blood-ui-win/*.c "$repo"/packaging/blood-ui-win/*.h "$blood_src/pkg/ui/win/"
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
bin=$(realpath -m "$out/fix-my-embed-linux-x86_64.bin")
(cd "$blood_src" && blood build panel.main -o "$bin")
bash "$repo/packaging/linux/make-extra.sh" "$out" "$bin"
