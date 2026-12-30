<p align="center">
  <img src="assets/icon.png" width="76" alt="">
</p>

<h1 align="center">fix my embed</h1>

<p align="center">Copy a social link. Paste a link that previews in chat.</p>

<p align="center">
  <a href="#install"><img alt="Windows and Linux" src="https://img.shields.io/badge/Windows_%C2%B7_Linux-x86__64-353535?style=flat-square&amp;labelColor=191919"></a>
  <a href="#build"><img alt="Written in Blood" src="https://img.shields.io/badge/Blood-0.0.27-353535?style=flat-square&amp;labelColor=191919"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-353535?style=flat-square&amp;labelColor=191919"></a>
</p>

<p align="center">
  <a href="#install">Install</a> &nbsp;·&nbsp;
  <a href="#usage">Usage</a> &nbsp;·&nbsp;
  <a href="#supported-sites">Supported sites</a> &nbsp;·&nbsp;
  <a href="#build">Build</a>
</p>

<p align="center">
  <img src="assets/panel.png" width="480" alt="The tray panel with auto-replace enabled and an X link rewritten to fixupx.com">
</p>

`fix my embed` runs in the system tray. When you copy a single supported link, it changes the domain and removes tracking parameters before you paste.

| | Link |
| :--- | :--- |
| Copy | `https://x.com/jack/status/20?s=20` |
| Paste | `https://fixupx.com/jack/status/20` |

## Install

Choose a file from the [latest release](https://github.com/KirbyHacks/fix-my-embed/releases/latest).

| System | Installation |
| :--- | :--- |
| Windows | Run `fix-my-embed-windows-x86_64-setup.exe` or extract the portable ZIP and open `fix-my-embed.exe`. |
| Debian or Ubuntu | `sudo apt install ./fix-my-embed_0.1.6_amd64.deb` |
| Arch Linux | `sudo pacman -U ./fix-my-embed-0.1.6-1-x86_64.pkg.tar.zst` |
| Other Linux | `chmod +x fix-my-embed-linux-x86_64.AppImage` and run the file. |

Windows setup asks whether to start the app at sign-in. It opens the panel after installation. At sign-in the app starts in the tray.

Linux needs a Vulkan driver and a desktop with a StatusNotifierItem tray. On GNOME, enable [AppIndicator support](https://extensions.gnome.org/extension/615/appindicator-support/). Use X11 or XWayland to position the panel next to the tray.

[Verify a download](docs/signatures.md)

## Updates

FME checks GitHub for stable releases shortly after launch and every six hours. Click **Update** in the panel to download, verify and restart. Debian and Arch ask for administrator approval. Portable Linux builds need `curl` and a writable install directory.

Clipboard contents stay on your device. Set `FME_NO_UPDATE=1` before launch to disable network checks. See [release instructions](docs/updates.md) for signing and publishing.

## Usage

Click the tray icon to open or close the panel. Use the switch to pause auto-replace, click a site to toggle it, or press <kbd>Esc</kbd> to close the panel. Hover over a site to see its replacement domain. Preferences are saved immediately and restored on the next launch.

Messages with text, multiple links and links that already use a preview domain stay unchanged. Unsupported clipboard contents are never shown in the panel.

The app rewrites links locally and saves only your preferences. When you share a rewritten link, the chat app or anyone opening it may contact the third-party service below.

## Supported sites

| Site | Preview domain | Site | Preview domain |
| :--- | :--- | :--- | :--- |
| X / Twitter | `fixupx.com` | Reddit | `vxreddit.com` |
| Instagram | `oginstagram.com` | Bluesky | `fxbsky.app` |
| TikTok | `tnktok.com` | Pixiv | `phixiv.net` |
| Threads | `fixthreads.net` | Facebook | `facebed.com` |

TikTok short links keep their `vm.` or `vt.` prefix.

## Build

The app is written in [Blood](https://github.com/anomalyco/blood) 0.0.27. Install `blood` and a C compiler with its linker (`gcc` 15+ or Clang 19+), and point `BLOOD_SRC` at a Blood source checkout that contains `pkg/ui`. The app code lives in `blood/`, `platform/` and `panel/`; the build scripts sync those packages into the checkout and compile `panel.main`.

Linux:

```sh
sudo apt install build-essential libdbus-1-dev libwayland-dev libxkbcommon-dev \
  libxcb1-dev libxcb-randr0-dev libharfbuzz-dev libfontconfig-dev \
  libfreetype-dev libvulkan-dev dpkg-dev libarchive-tools zstd
```

Also install wgpu-native v29 headers in `/usr/local/include/webgpu` and `libwgpu_native.so` in `/usr/local/lib`; no distribution package provides them. Then build:

```sh
BLOOD_SRC=/path/to/blood bash packaging/build-linux.sh
```

This writes the binary, setup packages and AppImage to `dist/linux/`. Packaging needs `dpkg-deb`, `bsdtar` and `zstd`; set `APPIMAGETOOL` for the AppImage. The binary links `libwgpu_native.so`, `libdbus-1.so.3`, `libwayland-client.so.0`, `libxkbcommon.so.0`, `libxcb.so.1`, `libxcb-randr.so.0`, `libharfbuzz.so.0`, `libfontconfig.so.1` and `libfreetype.so.6`.

Windows PowerShell:

```powershell
$env:BLOOD_SRC = "C:\path\to\blood"
powershell -File packaging\build-windows.ps1
```

This writes `fix-my-embed.exe`, the self-extracting `fix-my-embed-windows-x86_64-setup.exe` and the portable ZIP to `dist\windows\`. The executable embeds the app icon, manifest and version resource, and runs as a GUI app without a console window. The setup payload uses the `FMESETUP` trailer read by `platform/windows/platform_win.c`.

Tests in the Blood packages run with `blood test` from the same synced checkout:

```sh
blood test fme
```

## License

[MIT](LICENSE) © 2026 KirbyHacks. Built with [Blood](https://github.com/anomalyco/blood). Brand icons by [Simple Icons](https://simpleicons.org/).