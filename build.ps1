param([switch]$Check, [switch]$Sign)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot

# All variables are scoped to this build process. A standard MSVC setup
# is supported as well as the local GNU kit on the development machine.
$kit = Join-Path $env:LOCALAPPDATA 'DirizherDev'
$useKit = Test-Path -LiteralPath "$kit\cargo\bin\cargo.exe"
if ($useKit) {
    $kit = (New-Object -ComObject Scripting.FileSystemObject).GetFolder($kit).ShortPath
    $env:CARGO_HOME = Join-Path $kit 'cargo'
    $env:RUSTUP_HOME = Join-Path $kit 'rustup'
    $env:PATH = "$env:CARGO_HOME\bin;$kit\bin;$env:PATH"
    $env:CARGO_TARGET_DIR = Join-Path $kit 'target'
    $llvm = Join-Path $kit 'llvm-mingw-20261215-ucrt-x86_64'
    $env:DIRIZHER_LLVM = Join-Path $llvm 'bin'
    $env:RUSTFLAGS = "-Clinker=rust-lld.exe -Clinker-flavor=ld.lld -Clink-arg=-L$llvm\x86_64-w64-mingw32\lib"
    $env:RUSTFLAGS += " --remap-path-prefix=$kit=/build --remap-path-prefix=$env:USERPROFILE=/user"
}
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $PSScriptRoot 'target' }
if (-not $env:CARGO_HOME) { $env:CARGO_HOME = Join-Path $HOME '.cargo' }
if (-not (Get-Command -Name cargo -ErrorAction SilentlyContinue)) {
    throw 'Install Rust for Windows x64 with the MSVC build tools and Windows SDK.'
}
function Invoke-ProjectCargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "Cargo failed ($LASTEXITCODE)" }
}
if ($Check) {
    Invoke-ProjectCargo fmt --all '--' --check
    Invoke-ProjectCargo clippy --locked --release --all-targets '--' -D warnings
    Invoke-ProjectCargo test --locked --release --lib '--' --nocapture
}
Invoke-ProjectCargo build --locked --release --bins
$release = Join-Path $env:CARGO_TARGET_DIR 'release'
$out = Join-Path $PSScriptRoot 'dist'
New-Item -Path $out -ItemType Directory -Force | Out-Null
$version = (Get-Content -LiteralPath Cargo.toml | Select-String '^version = "([^"]+)"').Matches[0].Groups[1].Value
$registry = Join-Path $env:CARGO_HOME 'registry\src'
$gnu = (rustc -vV) -match 'host: x86_64-pc-windows-gnu'
if ($gnu) {
    $loader = Get-Item -Path "$registry\index.crates.io-*\webview2-com-sys-0.39.1\x64\WebView2Loader.dll" | Select-Object -First 1
    $digest = (Get-FileHash -LiteralPath $loader.FullName -Algorithm SHA256).Hash
    if ($digest -ne '86545B66CDB0603BC26B626FB9AD610CB6E71F28D468F5EA66DF23B03DDA96D5') {
        throw 'Unexpected WebView2Loader.dll. Review the locked WebView2 dependency.'
    }
}

# Include notices from the exact crates used for the Windows executable.
$licenses = [Text.StringBuilder]::new()
[void]$licenses.AppendLine('Dirizher - third-party software notices')
[void]$licenses.AppendLine('WebView2Loader.dll (c) Microsoft Corporation. https://developer.microsoft.com/microsoft-edge/webview2/')
$entries = Invoke-ProjectCargo tree --locked --prefix none --edges normal --format '{p} {l}' | ForEach-Object { $_ -replace ' \(\*\)$','' } | Sort-Object -Unique
foreach ($entry in $entries) {
    if ($entry -notmatch '^([a-zA-Z0-9_-]+) v([0-9a-zA-Z.+_-]+) (.+)$' -or $entry.StartsWith('dirizher ')) { continue }
    $crate = "$($Matches[1])-$($Matches[2])"
    $source = Get-Item -Path "$registry\index.crates.io-*\$crate" -ErrorAction SilentlyContinue | Select-Object -First 1
    [void]$licenses.AppendLine("`r`n==== $entry ====")
    if ($source) {
        $texts = Get-ChildItem -LiteralPath $source.FullName -File | Where-Object { $_.Name -match '^(LICENSE|COPYING|NOTICE)([-._]|$)' }
        foreach ($file in $texts) {
            [void]$licenses.AppendLine([IO.File]::ReadAllText($file.FullName))
        }
    }
}
$hashes = foreach ($role in @('teacher','student')) {
    $folder = Join-Path $out $role
    New-Item -Path $folder -ItemType Directory -Force | Out-Null
    $exe = Join-Path $folder "$role.exe"
    Copy-Item -LiteralPath "$release\$role.exe" -Destination $exe -Force
    $notice = Join-Path $folder 'THIRD-PARTY-NOTICES.txt'
    [IO.File]::WriteAllText($notice,$licenses.ToString())
    $files = @($exe,$notice)
    if ($gnu) {
        $dll = Join-Path $folder 'WebView2Loader.dll'
        Copy-Item -LiteralPath $loader.FullName -Destination $dll -Force
        $files += $dll
    }
    $archive = "dirizher-$role-$version-win64.zip"
    $dest = Join-Path $out $archive
    Compress-Archive -LiteralPath $files -DestinationPath $dest -Force
    "$((Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash.ToLowerInvariant())  $archive"
}
if ($Sign) {
    & "$release\publisher.exe" sign
    if ($LASTEXITCODE -ne 0) { throw 'Signing failed' }
    $hashes += "$((Get-FileHash -LiteralPath "$out\dirizher-update-v1.json" -Algorithm SHA256).Hash.ToLowerInvariant())  dirizher-update-v1.json"
}
$hashes | Set-Content -LiteralPath "$out\SHA256SUMS.txt" -Encoding ASCII
Write-Output $hashes
