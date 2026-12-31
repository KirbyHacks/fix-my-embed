# Publishing updates

1. Set the same stable version in `blood/updates.blood` (`CURRENT_VERSION`), `panel/package.blood` and `packaging/arch/PKGBUILD`. Use a new tag such as `v0.1.1` for each release.
2. Build both x86_64 releases in clean output directories with `packaging/build-windows.ps1` and `packaging/build-linux.sh` (with `APPIMAGETOOL` set for the Linux AppImage). Windows builds are unsigned: `fix-my-embed.exe`, `fix-my-embed-windows-x86_64-setup.exe` and the ZIP must have no Authenticode certificate table. Check that the setup payload matches `fix-my-embed.exe`. Put the executable, setup and ZIP in `dist/windows/`.
3. Run the following with Bash, Python 3 and Minisign:

```sh
FME_SIGNING_KEY=/path/to/updates.key bash packaging/sign-updates.sh
```

4. Attach `dist/updates.json`, `dist/updates.json.minisig` and every file named in the manifest to the same GitHub release. Upload the files individually with their original names. Include the installer, archives and [download signatures](signatures.md) too.
5. Publish the draft as the latest stable release of `KirbyHacks/fix-my-embed`. The tag must equal `v` followed by the manifest version.

Keep the private key outside the repository and back it up securely. Installed builds trust `docs/updates.pub`. Changing the key without a transition release prevents older builds from accepting updates. 0.1.1 is the transition release for the new signing key: 0.1.0 installs must install 0.1.1 manually once; 0.1.1 and later trust the new key.

The app requests `releases/latest/download/updates.json` and its signature using system curl. It verifies the signature before parsing the version and checks the download against the signed SHA-256 digest before installation. Windows and portable Linux builds replace the executable and restart it with `--updated`. Debian and Arch use `pkexec` with APT or pacman. Set `FME_NO_UPDATE=1` to skip update checks.