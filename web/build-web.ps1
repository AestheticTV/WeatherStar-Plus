# Builds the web version of WeatherSTAR Plus into web/dist:
#   wsplus.js + wsplus_bg.wasm (the app), index.html, the icon, and datapacks/ (linked from the
#   datapacks built by `wsplus --make-datapacks`, target/debug/datapacks by default).
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-bindgen-cli --version 0.2.130
# Then serve it with `wsplus --serve-web` (or any static web server) and open http://localhost:8080
param([string]$Datapacks = "")

$ErrorActionPreference = "Stop"
$app = Split-Path -Parent $PSScriptRoot
Set-Location $app

cargo build --release --target wasm32-unknown-unknown --bin wsplus
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$dist = Join-Path $app "web\dist"
New-Item -ItemType Directory -Force $dist | Out-Null
wasm-bindgen --target web --no-typescript --out-dir $dist --out-name wsplus "target\wasm32-unknown-unknown\release\wsplus.wasm"
if ($LASTEXITCODE -ne 0) { throw "wasm-bindgen failed" }

Copy-Item -Force "web\index.html" $dist
Copy-Item -Force "assets\icon\wsplus-256.png" $dist

# The datapacks: hard links where possible (no second copy on disk), else copies.
if ($Datapacks -eq "") { $Datapacks = Join-Path $app "target\debug\datapacks" }
$out = Join-Path $dist "datapacks"
New-Item -ItemType Directory -Force $out | Out-Null
foreach ($zip in Get-ChildItem -Path $Datapacks -Filter "weatherstar-plus-*.zip") {
    $dest = Join-Path $out $zip.Name
    if (Test-Path $dest) { Remove-Item -Force $dest }
    try { New-Item -ItemType HardLink -Path $dest -Target $zip.FullName | Out-Null }
    catch { Copy-Item -Force $zip.FullName $dest }
}
Copy-Item -Force (Join-Path $Datapacks "datapacks.json") $out -ErrorAction SilentlyContinue

Write-Host "Web version written to $dist"
