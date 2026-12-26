#Requires -Version 7.4
<#
.SYNOPSIS
  Construit l'installateur Windows de TeraPhoto Studio.
.DESCRIPTION
  1. l'interface ; 2. les deux moteurs isolés, dont l'empreinte est fixée dans
  l'application ; 3. l'application et son installateur, la liste des composants (CycloneDX)
  et le manifeste. L'installateur n'est pas signé.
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
  # Un PC neuf n'a pas les bibliothèques Visual C++ : nos programmes les contiennent.
  $env:CARGO_ENCODED_RUSTFLAGS = '-Ctarget-feature=+crt-static', "--remap-path-prefix=$caisses=crates", "--remap-path-prefix=$racine=src" -join [char]0x1f

  Write-Host '1/3  Interface'
  pnpm --dir $application run --silent build
  Write-Host '2/3  Moteur photo et moteur d''analyse'
  cargo build --release --locked --package tp-image-worker --package tp-ai-worker --quiet
  $dossier = Join-Path $application 'src-tauri/binaries'
  New-Item -ItemType Directory -Force $dossier | Out-Null
  $cible = 'x86_64-pc-windows-msvc.exe'
  Copy-Item 'target/release/tp-image-worker.exe' (Join-Path $dossier "tp-photo-engine-$cible")
  Copy-Item 'target/release/tp-ai-engine.exe' (Join-Path $dossier "tp-ai-engine-$cible")
  $raw = Join-Path $racine '.local/libraw/tp-raw.dll'
  if (-not (Test-Path $raw)) { & (Join-Path $PSScriptRoot 'libraw.ps1') }
  Copy-Item $raw (Join-Path $dossier 'tp-raw.dll')
  $heic = Join-Path $racine '.local/libde265/tp-heic.dll'
  if (-not (Test-Path $heic)) { & (Join-Path $PSScriptRoot 'heic.ps1') }
  Copy-Item $heic (Join-Path $dossier 'tp-heic.dll')
  & (Join-Path $PSScriptRoot 'modeles.ps1') | Out-Null
  $modeles = Join-Path $racine '.local/modeles'
  foreach ($nom in 'onnxruntime.dll', 'DirectML.dll') { Copy-Item (Join-Path $modeles $nom) $dossier }
  New-Item -ItemType Directory -Force (Join-Path $dossier 'modeles') | Out-Null
  $noms = (Get-Content 'tools/models/files.json' -Raw | ConvertFrom-Json).name -like '*.onnx'
  foreach ($nom in $noms) { Copy-Item (Join-Path $modeles $nom) (Join-Path $dossier 'modeles') }
  # Bibliothèques Visual C++ dont ONNX Runtime a besoin (ADR-08, droits au doc 18).
  $visual = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
  $crt = Get-ChildItem "$visual\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory | Sort-Object FullName | Select-Object -Last 1
  foreach ($nom in 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') { Copy-Item (Join-Path $crt $nom) $dossier }
  $python = Join-Path $racine '.local/venv/Scripts/python.exe'
  & $python -I tools/python/checks/imports.py $dossier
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
  & $python -I tools/python/checks/sbom.py $final.FullName $dossier
  '{0}  {1:n1} Mo  sha256 {2}' -f $final.Name, ($final.Length / 1MB), $empreinte
}
finally {
  Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction Ignore
  Pop-Location
}
