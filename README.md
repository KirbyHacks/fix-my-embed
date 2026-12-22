<p align="center">
  <img src="assets/icon.png" width="76" alt="">
</p>

<h1 align="center">fix my embed</h1>

<p align="center">Copy a social link. Paste a link that previews in chat.</p>

<p align="center">
  <a href="#install"><img alt="Windows and Linux" src="https://img.shields.io/badge/Windows_%C2%B7_Linux-x86__64-353535?style=flat-square&amp;labelColor=191919"></a>
  <a href="#build"><img alt="Written in Rust" src="https://img.shields.io/badge/Rust-2024-353535?style=flat-square&amp;logo=rust&amp;labelColor=191919"></a>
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
| Debian or Ubuntu | `sudo apt install ./fix-my-embed_0.1.0_amd64.deb` |
| Arch Linux | `sudo pacman -U ./fix-my-embed-0.1.0-1-x86_64.pkg.tar.zst` |
| Other Linux | `chmod +x fix-my-embed-linux-x86_64.AppImage` and run the file. |

Windows setup asks whether to start the app at sign-in. It opens the panel after installation. At sign-in the app starts in the tray.

Linux needs a Vulkan driver and a desktop with a StatusNotifierItem tray. On GNOME, enable [AppIndicator support](https://extensions.gnome.org/extension/615/appindicator-support/). Use X11 or XWayland to position the panel next to the tray.

[Verify a download](docs/signatures.md)

## Updates

FME checks GitHub for stable releases shortly after launch and every six hours. Click **Update** in the panel to download, verify and restart. Debian and Arch ask for administrator approval. Portable Linux builds need `curl` and a writable install directory.

Clipboard contents stay on your device. Set `FME_NO_UPDATE=1` before launch to disable network checks. See [release instructions](docs/updates.md) for signing and publishing.

## Usage

Click the tray icon to pause auto-replace or toggle individual sites. Hover over a site to see its replacement domain. Press <kbd>Esc</kbd> to close the panel.

Messages with text, multiple links and links that already use a preview domain stay unchanged.

The app rewrites links locally and saves only your preferences. When you share a rewritten link, the chat app or anyone opening it may contact the third-party service below.

## Supported sites

| Site | Preview domain | Site | Preview domain |
| :--- | :--- | :--- | :--- |
| X / Twitter | `fixupx.com` | Reddit | `vxreddit.com` |
| Instagram | `kkinstagram.com` | Bluesky | `fxbsky.app` |
| TikTok | `tnktok.com` | Pixiv | `phixiv.net` |
| Threads | `fixthreads.net` | Facebook | `facebed.com` |

TikTok short links keep their `vm.` or `vt.` prefix.

## Build

Install [Rust](https://rustup.rs/) and run these commands in the project directory:

```sh
cargo test --locked
cargo build --release --locked
```

The executable is in `target/release/`. Windows GNU builds need MinGW-w64 with `dlltool` on `PATH`.

## License

[MIT](LICENSE) © 2026 rLow. Built with [Rune](https://github.com/anomalyco/rune). Brand icons by [Simple Icons](https://simpleicons.org/).