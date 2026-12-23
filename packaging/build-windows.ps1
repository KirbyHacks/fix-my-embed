# Builds the Windows app, self-extracting setup and portable ZIP with the Blood toolchain.
# Set BLOOD_SRC to a Blood 0.0.19 source checkout and have blood + the Windows C toolchain on PATH.
param(
    [string]$BloodSrc = $env:BLOOD_SRC,
    [string]$OutDir = ""
)
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
if (-not $BloodSrc) { throw "Set BLOOD_SRC to a Blood source checkout (contains pkg/ui)." }
if (-not $OutDir) { $OutDir = Join-Path $repo "dist\windows" }
$BloodSrc = (Resolve-Path $BloodSrc).Path
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path

$fme = Join-Path $BloodSrc "pkg\fme"
$panel = Join-Path $BloodSrc "pkg\panel"
$platform = Join-Path $BloodSrc "pkg\platform"
New-Item -ItemType Directory -Force -Path $fme,$panel,"$platform\windows","$platform\linux" | Out-Null
Copy-Item "$repo\blood\*.blood" $fme -Force
Copy-Item "$repo\panel\main.blood","$repo\panel\tray_icon.blood","$repo\panel\icon_data.blood","$repo\panel\icons_data.blood" $panel -Force
Copy-Item "$repo\platform\package.blood","$repo\platform\platform.blood" $platform -Force
Copy-Item "$repo\platform\windows\*.c" "$platform\windows" -Force
Copy-Item "$repo\platform\linux\*.c" "$platform\linux" -Force

# The workspace member manifest points at the checkout's sibling packages.
$manifest = @'
Package {
    name: "panel"
    version: "0.1.0"
    entry: "panel.main"
    caps: [.Env, .Stdio, .Fs, .Clock, .Process]
    deps: [
        Dep { name: "ui", source: .Path { path: "../ui" }, allow_ffi: true }
        Dep { name: "ui.app", source: .Path { path: "../ui/app" }, allow_ffi: true }
        Dep { name: "fme", source: .Path { path: "../fme" }, caps: [.Env, .Fs, .Process] }
        Dep { name: "platform", source: .Path { path: "../platform" }, allow_ffi: true }
    ]
}
'@
[IO.File]::WriteAllText((Join-Path $panel "package.blood"), $manifest, [Text.UTF8Encoding]::new($false))

Set-Location $BloodSrc
$app = Join-Path $OutDir "fix-my-embed.exe"
& blood build panel.main -o $app
if ($LASTEXITCODE -ne 0) { throw "blood build failed" }

$setup = Join-Path $OutDir "fix-my-embed-windows-x86_64-setup.exe"
Copy-Item $app $setup -Force
$payload = [IO.File]::ReadAllBytes($app)
$stream = [IO.File]::Open($setup, [IO.FileMode]::Append, [IO.FileAccess]::Write)
try {
    $stream.Write($payload, 0, $payload.Length)
    $trailer = New-Object byte[] 16
    [Text.Encoding]::ASCII.GetBytes("FMESETUP").CopyTo($trailer, 0)
    [BitConverter]::GetBytes([uint64]$payload.Length).CopyTo($trailer, 8)
    $stream.Write($trailer, 0, 16)
} finally { $stream.Dispose() }

$stage = Join-Path $OutDir "zip-stage"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item $app (Join-Path $stage "fix-my-embed.exe")
Copy-Item (Join-Path $repo "LICENSE") (Join-Path $stage "LICENSE")
$zip = Join-Path $OutDir "fix-my-embed-windows-x86_64.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Add-Type -AssemblyName System.IO.Compression.FileSystem
[IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip)
Remove-Item $stage -Recurse -Force
Write-Output "built $app"
Write-Output "built $setup"
Write-Output "built $zip"
