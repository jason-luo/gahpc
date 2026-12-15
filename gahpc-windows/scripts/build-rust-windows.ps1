<#
.SYNOPSIS
  Build gahpc-windows.exe natively on Windows (MSVC or GNU toolchain).

.DESCRIPTION
  Use this script when you are already on Windows. The companion Bash script
  (gahpc-windows/scripts/build-rust-windows.sh) is for cross-compiling from macOS/Linux and
  needs zig or mingw-w64; a native Windows build needs neither.

  Default: x86_64-pc-windows-msvc with rc.exe from the Windows SDK.
  The tray icons are always embedded via include_bytes! in the Rust source;
  the version resource is optional and only adds PE file/version metadata.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File gahpc-windows\scripts\build-rust-windows.ps1

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File gahpc-windows\scripts\build-rust-windows.ps1 -Target x86_64-pc-windows-gnu
#>
param(
    [ValidateSet(
        'x86_64-pc-windows-msvc',
        'aarch64-pc-windows-msvc',
        'x86_64-pc-windows-gnu',
        'aarch64-pc-windows-gnu'
    )]
    [string] $Target = 'x86_64-pc-windows-msvc',

    [switch] $SkipResource
)

$ErrorActionPreference = 'Stop'

$ScriptDir  = Split-Path -Parent $MyInvocation.MyCommand.Definition
$ProjectDir = Split-Path -Parent (Split-Path -Parent $ScriptDir)
$WindowsDir = Join-Path $ProjectDir 'gahpc-windows'
$DestDir    = Join-Path $ProjectDir 'build\windows'
$ObjDir     = Join-Path $DestDir 'obj'
$ResFile    = Join-Path $ObjDir 'version.res'

function Find-Tool {
    param([string[]] $Names)
    foreach ($name in $Names) {
        $found = Get-Command $name -ErrorAction SilentlyContinue
        if ($found) { return $found.Source }
    }
    return $null
}

function Find-SdkRc {
    param([string] $Arch)

    $kits = [Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
    if (-not $kits) { $kits = [Environment]::GetEnvironmentVariable('ProgramFiles') }
    if (-not $kits) { return $null }

    $binRoot = Join-Path $kits 'Windows Kits\10\bin'
    if (-not (Test-Path $binRoot)) { return $null }

    # Newest SDK version first, e.g. 10\bin\10.0.22621.0\x64\rc.exe
    $dirs = Get-ChildItem -Path $binRoot -Directory -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending
    foreach ($dir in $dirs) {
        $candidate = Join-Path (Join-Path $dir.FullName $Arch) 'rc.exe'
        if (Test-Path $candidate) { return $candidate }
    }
    return $null
}

# 1. Locate cargo (rustup installs to %USERPROFILE%\.cargo\bin but it is not
#    always on PATH in a plain PowerShell session).
$cargo = Find-Tool @('cargo.exe', 'cargo')
if (-not $cargo) {
    $fallback = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
    if (Test-Path $fallback) {
        $cargo = $fallback
        $env:PATH = "$(Split-Path $cargo);$env:PATH"
    } else {
        throw 'cargo not found. Install Rust from https://rustup.rs first.'
    }
}

if (-not (Test-Path $WindowsDir)) {
    throw "gahpc-windows crate is missing at $WindowsDir"
}

Write-Host "Building gahpc-windows ($Target) natively on Windows..."

# 2. Install the Rust standard library for the target if needed.
if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
    $rustupFallback = Join-Path $env:USERPROFILE '.cargo\bin\rustup.exe'
    if (Test-Path $rustupFallback) { $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH" }
    else { throw 'rustup not found. Install Rust from https://rustup.rs first.' }
}
$installed = & rustup target list --installed
if ($LASTEXITCODE -ne 0) { throw 'rustup target list failed. Is rustup installed?' }
if ($installed -notcontains $Target) {
    & rustup target add $Target
    if ($LASTEXITCODE -ne 0) { throw "failed to install target $Target" }
}

# 3. Compile the optional PE version resource.
New-Item -ItemType Directory -Force -Path $ObjDir | Out-Null
if (Test-Path $ResFile) { Remove-Item $ResFile -Force }

if (-not $SkipResource) {
    $rcFound = $null
    if ($Target -like '*-msvc') {
        $arch = if ($Target -like 'aarch64-*') { 'arm64' } else { 'x64' }
        $rcFound = Find-Tool @('rc.exe')
        if (-not $rcFound) { $rcFound = Find-SdkRc -Arch $arch }
        if ($rcFound) {
            & $rcFound /nologo /i "$WindowsDir\resources" /fo "$ResFile" "$WindowsDir\resources\version.rc"
        }
    } else {
        $rcFound = Find-Tool @('x86_64-w64-mingw32-windres.exe', 'windres.exe', 'windres')
        if ($rcFound) {
            & $rcFound -I "$WindowsDir\resources" -O coff "$WindowsDir\resources\version.rc" "$ResFile"
        }
    }

    if ($rcFound) {
        if ($LASTEXITCODE -ne 0 -or -not (Test-Path $ResFile)) {
            throw "resource compiler failed ($rcFound, exit $LASTEXITCODE)"
        }
    } else {
        Write-Warning 'No resource compiler found: version resource skipped (tray icons are still embedded).'
    }
}

# 4. Pass the .res file to rustc without quoting problems on paths with spaces.
#    CARGO_ENCODED_RUSTFLAGS is U+001F-separated, so "C:\Program Files\..." stays one arg.
#    De-duplicate: if this script was already run in the same shell session, the
#    variable still holds our link-arg from last time. Appending again links the
#    .res twice -> CVTRES CVT1100 "duplicate resource" / LNK1123.
if (Test-Path $ResFile) {
    $sep = [char]0x1F
    $needle = "link-arg=$ResFile"
    $kept = [System.Collections.Generic.List[string]]::new()
    if ($env:CARGO_ENCODED_RUSTFLAGS) {
        foreach ($token in $env:CARGO_ENCODED_RUSTFLAGS.Split($sep)) {
            if (-not $token) { continue }
            if ($token -eq $needle) {
                # Drop the matching '-C' if it directly precedes this link-arg.
                if ($kept.Count -gt 0 -and $kept[$kept.Count - 1] -eq '-C') {
                    $kept.RemoveAt($kept.Count - 1)
                }
                continue
            }
            $kept.Add($token)
        }
    }
    # Always re-add exactly one fresh pair; this also heals an already-
    # duplicated value left over from an earlier run in the same shell.
    $env:CARGO_ENCODED_RUSTFLAGS = (@($kept) + @('-C', $needle)) -join $sep
}

# 5. Build.
Push-Location $WindowsDir
try {
    & $cargo build --release --target $Target
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}

# 6. Collect artifacts.
$exePath = Join-Path $WindowsDir "target\$Target\release\gahpc-windows.exe"
if (-not (Test-Path $exePath)) { throw "expected executable not found: $exePath" }

New-Item -ItemType Directory -Force -Path $DestDir | Out-Null
Copy-Item $exePath (Join-Path $DestDir 'gahpc-windows.exe') -Force
Copy-Item (Join-Path $WindowsDir 'install-autostart.ps1') $DestDir -Force
Copy-Item (Join-Path $WindowsDir 'uninstall-autostart.ps1') $DestDir -Force
Copy-Item (Join-Path $WindowsDir 'client.example.json') $DestDir -Force

Write-Host "Built: $(Join-Path $DestDir 'gahpc-windows.exe')"
Write-Host 'Copy client.example.json to client.json in the same folder (portable mode),'
Write-Host 'or put client.json in %APPDATA%\ahpc\. Run install-autostart.ps1 for login autostart.'
