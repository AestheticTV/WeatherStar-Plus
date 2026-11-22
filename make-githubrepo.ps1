# Copies the source files into githubrepo\, ready to upload to GitHub (with Git LFS for the
# assets; see repo-files\README.md). Run it again after changes: it refreshes the copy and keeps
# githubrepo\.git if you've made it a repository there.
# Left out on purpose: build output (target, web\dist), test pictures (shots), and everything
# decrypted from the original simulator's Data.000 (assets\ws4000-assets.zip, the datapacks).

$ErrorActionPreference = "Stop"
$app = $PSScriptRoot
$out = Join-Path $app "githubrepo"
New-Item -ItemType Directory -Force $out | Out-Null

# Folders mirrored exactly (/MIR also removes files deleted here).
$folders = @("src", "assets\pack-src", "assets\font-originals", "assets\icon")
foreach ($f in $folders) {
    robocopy (Join-Path $app $f) (Join-Path $out $f) /MIR /NFL /NDL /NJH /NJS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "copying $f failed ($LASTEXITCODE)" }
}

# Single files.
$files = @("Cargo.toml", "Cargo.lock", "build.rs", "MECHANICS.md", "mechanics.json",
           "start-service.cmd", "stop-service.cmd", "make-githubrepo.ps1",
           "web\index.html", "web\build-web.ps1")
foreach ($f in $files) {
    $dest = Join-Path $out $f
    New-Item -ItemType Directory -Force (Split-Path $dest) | Out-Null
    Copy-Item -Force (Join-Path $app $f) $dest
}

# README, .gitignore and .gitattributes for the repository.
Copy-Item -Force (Join-Path $app "repo-files\README.md") $out
Copy-Item -Force (Join-Path $app "repo-files\.gitignore") $out
Copy-Item -Force (Join-Path $app "repo-files\.gitattributes") $out
New-Item -ItemType Directory -Force (Join-Path $out "repo-files") | Out-Null
Copy-Item -Force (Join-Path $app "repo-files\*") (Join-Path $out "repo-files")
Copy-Item -Force (Join-Path $app "repo-files\.git*") (Join-Path $out "repo-files")

$size = (Get-ChildItem -Recurse -File $out | Where-Object { $_.FullName -notlike "*\.git\*" } | Measure-Object Length -Sum).Sum
Write-Host ("githubrepo written: {0} files, {1:N0} MB" -f (Get-ChildItem -Recurse -File $out | Where-Object { $_.FullName -notlike "*\.git\*" }).Count, ($size / 1MB))
