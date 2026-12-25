#Requires -Version 7.4
<#
.SYNOPSIS
  Construit l'installateur Windows de TeraPhoto Studio.
.DESCRIPTION
  1. l'interface ; 2. le moteur photo, dont l'empreinte est fixée dans l'application ;
  3. l'application et son installateur. L'installateur n'est pas signé.
  Résultat : .local/livrables/
.EXAMPLE
  pwsh -NoProfile -File scripts/build.ps1
#>
[CmdletBinding()]
param()

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
$racine = Split-Path $PSScriptRoot -Parent
$application = Join-Path $racine 'apps/desktop'
Push-Location $racine
try {
  # Les chemins de cet ordinateur ne doivent pas se retrouver dans les programmes.
  $caisses = Join-Path ($env:CARGO_HOME ?? (Join-Path $HOME '.cargo')) 'registry/src'
  $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$caisses=crates", "--remap-path-prefix=$racine=src" -join [char]0x1f

  Write-Host '1/3  Interface'
  pnpm --dir $application run --silent build
  Write-Host '2/3  Moteur photo'
  cargo build --release --locked --package tp-image-worker --quiet
  $dossier = Join-Path $application 'src-tauri/binaries'
  New-Item -ItemType Directory -Force $dossier | Out-Null
  $moteur = Join-Path $dossier 'tp-photo-engine-x86_64-pc-windows-msvc.exe'
  Copy-Item 'target/release/tp-image-worker.exe' $moteur
  $raw = Join-Path $racine '.local/libraw/tp-raw.dll'
  if (-not (Test-Path $raw)) { & (Join-Path $PSScriptRoot 'libraw.ps1') }
  Copy-Item $raw (Join-Path $dossier 'tp-raw.dll')
  $python = Join-Path $racine '.local/venv/Scripts/python.exe'
  & $python -I tools/python/checks/notices.py (Join-Path $dossier 'licences-tierces.txt')
  Write-Host '3/3  Application et installateur'
  Push-Location $application
  try { pnpm exec tauri build --ci --config src-tauri/tauri.bundle.json '--' --locked }
  finally { Pop-Location }

  $livrables = Join-Path $racine '.local/livrables'
  New-Item -ItemType Directory -Force $livrables | Out-Null
  $version = (Get-Content (Join-Path $application 'src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json).version
  $produit = Get-Item "target/release/bundle/nsis/TeraPhoto Studio_${version}_x64-setup.exe"
  $final = Copy-Item $produit (Join-Path $livrables "TeraPhoto-Studio-$version-installateur.exe") -PassThru
  $empreinte = (Get-FileHash $final -Algorithm SHA256).Hash.ToLowerInvariant()
  "$empreinte  $($final.Name)" | Set-Content "$final.sha256" -Encoding ascii
  '{0}  {1:n1} Mo  sha256 {2}' -f $final.Name, ($final.Length / 1MB), $empreinte
}
finally {
  Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction Ignore
  Pop-Location
}
