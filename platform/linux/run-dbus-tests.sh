#!/usr/bin/env bash
# Runs the ISS-13 D-Bus tray regression tests.
#   bash platform/linux/run-dbus-tests.sh
#   bash platform/linux/run-dbus-tests.sh --app /path/to/fix-my-embed
# The first form compiles test_dbus_layout.c against platform_linux.c with
# libdbus and checks the menu/SNI message sequences. --app also runs the
# Python mock StatusNotifierWatcher end-to-end test (needs Xvfb, dbus-daemon,
# dbus-monitor, python3-dbus and python3-gi).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
app=""
outdir=""
while [ $# -gt 0 ]; do
  case "$1" in
    --app)
      [ $# -ge 2 ] || { echo "--app needs a binary path" >&2; exit 2; }
      app=$2
      shift 2
      ;;
    --outdir)
      [ $# -ge 2 ] || { echo "--outdir needs a path" >&2; exit 2; }
      outdir=$2
      shift 2
      ;;
    -h|--help)
      sed -n '2,8p' "$0"
      exit 0
      ;;
    *)
      echo "unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cc_bin=${CC:-cc}
src=${PLATFORM_SOURCE:-$here/platform_linux.c}
"$cc_bin" -std=gnu11 -Wall -Wextra -Wno-format-truncation \
  $(pkg-config --cflags dbus-1) \
  -DPLATFORM_LINUX_C="\"$src\"" \
  "$here/test_dbus_layout.c" $(pkg-config --libs dbus-1) \
  -o "$tmp/test_dbus_layout"
"$tmp/test_dbus_layout"

if [ -n "$app" ]; then
  echo
  echo "# running end-to-end StatusNotifierWatcher test against $app"
  if [ -n "$outdir" ]; then
    python3 "$here/test_statusnotifier_tray.py" --app "$app" --outdir "$outdir"
  else
    python3 "$here/test_statusnotifier_tray.py" --app "$app" --outdir "$tmp/e2e"
  fi
fi
