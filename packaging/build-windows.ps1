# Builds the Windows app, self-extracting setup and portable ZIP with the Blood toolchain.
# Set BLOOD_SRC to a Blood 0.0.25 source checkout and have blood + the Windows C toolchain on PATH.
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

Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class PeIcon {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern IntPtr BeginUpdateResourceW(string file, bool deleteExisting);
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool UpdateResourceW(IntPtr update, IntPtr type, IntPtr name, ushort lang, byte[] data, uint size);
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool EndUpdateResourceW(IntPtr update, bool discard);
}
'@

function Add-PeIcon([string]$Exe, [string]$Ico) {
    $bytes = [IO.File]::ReadAllBytes($Ico)
    if ($bytes.Length -lt 6 -or [BitConverter]::ToUInt16($bytes, 0) -ne 0 -or [BitConverter]::ToUInt16($bytes, 2) -ne 1) {
        throw "invalid icon file: $Ico"
    }
    $count = [BitConverter]::ToUInt16($bytes, 4)
    if ($count -eq 0 -or $bytes.Length -lt 6 + 16 * $count) { throw "invalid icon directory: $Ico" }
    $images = @()
    for ($i = 0; $i -lt $count; $i++) {
        $o = 6 + $i * 16
        $size = [BitConverter]::ToUInt32($bytes, $o + 8)
        $off = [BitConverter]::ToUInt32($bytes, $o + 12)
        if ($size -eq 0 -or $off + $size -gt $bytes.Length) { throw "invalid icon image $i in $Ico" }
        $data = New-Object byte[] $size
        [Array]::Copy($bytes, $off, $data, 0, $size)
        $images += ,@($bytes[$o], $bytes[$o + 1], $bytes[$o + 2], $bytes[$o + 3], $bytes[$o + 4], $bytes[$o + 5], $size, $data)
    }
    $group = New-Object byte[] (6 + 14 * $count)
    [BitConverter]::GetBytes([uint16]1).CopyTo($group, 2)
    [BitConverter]::GetBytes([uint16]$count).CopyTo($group, 4)
    for ($i = 0; $i -lt $count; $i++) {
        $g = 6 + $i * 14
        $img = $images[$i]
        $group[$g] = $img[0]; $group[$g + 1] = $img[1]; $group[$g + 2] = $img[2]; $group[$g + 3] = $img[3]
        [BitConverter]::GetBytes([uint16]$img[4]).CopyTo($group, $g + 4)
        [BitConverter]::GetBytes([uint16]$img[5]).CopyTo($group, $g + 6)
        [BitConverter]::GetBytes([uint32]$img[6]).CopyTo($group, $g + 8)
        [BitConverter]::GetBytes([uint16]($i + 1)).CopyTo($group, $g + 12)
    }
    $h = [PeIcon]::BeginUpdateResourceW($Exe, $false)
    if ($h -eq [IntPtr]::Zero) { throw "BeginUpdateResource failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
    try {
        for ($i = 0; $i -lt $count; $i++) {
            $img = $images[$i]
            if (-not [PeIcon]::UpdateResourceW($h, [IntPtr]3, [IntPtr]($i + 1), 1033, $img[7], [uint32]$img[6])) {
                throw "UpdateResource RT_ICON failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
            }
        }
        if (-not [PeIcon]::UpdateResourceW($h, [IntPtr]14, [IntPtr]1, 1033, $group, [uint32]$group.Length)) {
            throw "UpdateResource RT_GROUP_ICON failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
        }
        if (-not [PeIcon]::EndUpdateResourceW($h, $false)) {
            $h = [IntPtr]::Zero
            throw "EndUpdateResource failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
        }
        $h = [IntPtr]::Zero
    } finally {
        if ($h -ne [IntPtr]::Zero) { [PeIcon]::EndUpdateResourceW($h, $true) | Out-Null }
    }
}

$fme = Join-Path $BloodSrc "pkg\fme"
$panel = Join-Path $BloodSrc "pkg\panel"
$platform = Join-Path $BloodSrc "pkg\platform"
New-Item -ItemType Directory -Force -Path $fme,$panel,"$platform\windows","$platform\linux" | Out-Null
Copy-Item "$repo\blood\*.blood" $fme -Force
Copy-Item "$repo\panel\main.blood","$repo\panel\tray_icon.blood","$repo\panel\icon_data.blood","$repo\panel\icons_data.blood" $panel -Force
Copy-Item "$repo\platform\package.blood","$repo\platform\platform.blood" $platform -Force
Copy-Item "$repo\platform\windows\*.c" "$platform\windows" -Force
Copy-Item "$repo\platform\linux\*.c" "$platform\linux" -Force
$uiwin = Join-Path $BloodSrc "pkg\ui\win"
if (-not (Test-Path $uiwin)) { throw "missing $uiwin in Blood source checkout" }
Copy-Item "$repo\packaging\blood-ui-win\*.c","$repo\packaging\blood-ui-win\*.h" $uiwin -Force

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
        Dep { name: "motion", source: .Path { path: "../motion" } }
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
Add-PeIcon $app (Join-Path $repo "assets\icon.ico")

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
