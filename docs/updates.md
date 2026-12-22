# Publishing updates

1. Set the same stable version in `Cargo.toml`, `Cargo.lock` and `packaging/arch/PKGBUILD`. Use a new tag such as `v0.1.1` for each release.
2. Build both x86_64 releases in clean output directories. Sign the Windows executable before bundling. Put the signed executable in `dist/windows/`. Run `packaging/linux/make-extra.sh` with `APPIMAGETOOL` set and `dist/linux` as the destination.
3. Run the following with Bash, Python 3 and Minisign:

```sh
FME_SIGNING_KEY=/path/to/updates.key bash packaging/sign-updates.sh
```

4. Attach `dist/updates.json`, `dist/updates.json.minisig` and every file named in the manifest to the same GitHub release. Upload the files individually with their original names. Include the installer, archives and [download signatures](signatures.md) too.
5. Publish the draft as the latest stable release of `KirbyHacks/fix-my-embed`. The tag must equal `v` followed by the manifest version.

Keep the private key outside the repository and back it up securely. Installed builds trust `docs/updates.pub`. Changing the key without a transition release prevents older builds from accepting updates.

The app requests `releases/latest/download/updates.json` and its signature using system curl. It verifies the signature before parsing the version and checks the download against the signed SHA-256 digest before installation. Windows and portable Linux builds replace the executable. Debian and Arch use `pkexec` with APT or pacman. Debug and headless runs skip update checks.