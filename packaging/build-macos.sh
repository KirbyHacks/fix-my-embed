#!/usr/bin/env bash
# Build a native macOS .app bundle with Blood v0.0.28.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
blood_src=${BLOOD_SRC:?Set BLOOD_SRC to a Blood v0.0.28 source checkout}
blood_bin=${BLOOD_BIN:-blood}
out=${OUT_DIR:-$repo/dist/macos}
if [ ! -d "$blood_src/pkg/ui" ]; then
  echo "missing Blood source checkout: set BLOOD_SRC to a Blood v0.0.28 source checkout" >&2
  exit 1
fi
mkdir -p "$blood_src/pkg/fme" "$blood_src/pkg/panel" "$blood_src/pkg/platform" "$blood_src/pkg/platform/windows" "$blood_src/pkg/platform/linux" "$blood_src/pkg/platform/macos"
cp "$repo"/blood/*.blood "$blood_src/pkg/fme/"
cp "$repo"/panel/main.blood "$repo"/panel/tray_icon.blood "$repo"/panel/icon_data.blood "$repo"/panel/icons_data.blood "$blood_src/pkg/panel/"
cp "$repo"/platform/package.blood "$repo"/platform/platform.blood "$blood_src/pkg/platform/"
cp "$repo"/platform/windows/*.c "$blood_src/pkg/platform/windows/"
cp "$repo"/platform/linux/*.c "$blood_src/pkg/platform/linux/"
cp "$repo"/platform/macos/*.m "$blood_src/pkg/platform/macos/"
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
bin="$out/fix-my-embed"
(cd "$blood_src" && "$blood_bin" build panel.main --release -o "$bin")
app="$out/fix-my-embed.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
mv "$bin" "$app/Contents/MacOS/fix-my-embed"
cat > "$app/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDisplayName</key><string>fix my embed</string>
  <key>CFBundleExecutable</key><string>fix-my-embed</string>
  <key>CFBundleIdentifier</key><string>dev.rlow.fixmyembed</string>
  <key>CFBundleName</key><string>fix my embed</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>0.1.8</string>
  <key>CFBundleShortVersionString</key><string>0.1.8</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
if [ -f "$repo/assets/icon.icns" ]; then
  cp "$repo/assets/icon.icns" "$app/Contents/Resources/icon.icns"
fi
echo "built $app"