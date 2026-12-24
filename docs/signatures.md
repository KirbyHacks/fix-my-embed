# Verify a download

Download the file and its matching `.asc` signature. Get the [public key](release.asc) separately and compare its fingerprint with a copy you trust.

```text
7BB0 F2A6 B972 B889 64E4  B1F9 ABA1 EE13 89C1 4957
```

For example, to check the AppImage with GnuPG:

```sh
gpg --show-keys --fingerprint release.asc
gpg --import release.asc
gpg --verify fix-my-embed-linux-x86_64.AppImage.asc fix-my-embed-linux-x86_64.AppImage
```

Use the same commands with the corresponding filenames for Windows, Debian or Arch. A good signature confirms that the file matches what the key holder signed. GnuPG can still report that the key's owner is unknown.

## Windows

The installer and portable executable also carry a self-signed Authenticode signature. Windows may show an unknown publisher warning. You can check the signature against the [project certificate](windows.pem) with `osslsigncode` without changing the Windows trust store.

```sh
osslsigncode verify -CAfile windows.pem -in fix-my-embed.exe
```