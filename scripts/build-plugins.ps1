# Builds every plugin and copies the exes listed in payload.txt into payload\. No admin needed.
#   powershell -ExecutionPolicy Bypass -File scripts\build-plugins.ps1
# cargo only rebuilds what changed, so this is also the fast path after editing one plugin.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
function Build([string]$dir, [string[]]$a) {
    Push-Location $dir
    try { cargo build --release @a; if ($LASTEXITCODE) { throw "cargo build failed in $dir" } } finally { Pop-Location }
}
Build $root '--workspace', '--exclude', 'plugin-launcher' # the launcher embeds payload\, so it is built after the copy
Build "$root\plugins\rust-search" @()                     # outside the workspace (needs panic = unwind, see Cargo.toml)
# A 32-bit client needs a PE32 shim, even when the bar itself is 64-bit.
rustup target add i686-pc-windows-msvc
if ($LASTEXITCODE) { throw 'Could not install the Rust x86 target' }
Build $root '-p', 'winrust-dialog-shim', '--target', 'i686-pc-windows-msvc'
if ($env:GITHUB_ACTIONS -eq 'true') {
    $env:WINRUST_TEST_SHIM = "$root\target\i686-pc-windows-msvc\release\winrust_dialog_shim.dll"
    cargo test --manifest-path "$root\Cargo.toml" --release -p winrust-dialog-shim --target i686-pc-windows-msvc
    if ($LASTEXITCODE) { throw 'x86 dialog tests failed' }
}
New-Item -ItemType Directory -Force "$root\payload" | Out-Null
foreach ($l in Get-Content "$root\payload.txt") {
    if ($l -match '^\s*(#|$)') { continue }
    $name, $src = $l -split '=', 2
    Copy-Item (Join-Path $root $src.Trim()) (Join-Path "$root\payload" $name.Trim()) -Force
}
Write-Host "payload\ refreshed"
