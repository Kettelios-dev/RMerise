# Windows : compile et copie l'exécutable seul dans target\package (aucune installation nécessaire).
# Usage : powershell -ExecutionPolicy Bypass -File packaging\package.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
cargo build --release
if ($LASTEXITCODE -ne 0) { throw "échec de la compilation" }
$out = Join-Path $root "target\package"
New-Item -ItemType Directory -Force $out | Out-Null
$exe = Join-Path $out "Rmerise-$version-windows-x64.exe"
Copy-Item target\release\rmerise.exe $exe -Force
Write-Host "Exécutable : $exe"
