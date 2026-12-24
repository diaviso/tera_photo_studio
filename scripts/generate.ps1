#Requires -Version 7.4
<#
.SYNOPSIS
  Refait les fichiers générés : schémas JSON, types TypeScript, images de test.
.PARAMETER Images
  Refait aussi les images de test et leur manifeste.
#>
[CmdletBinding()]
param([switch]$Images)

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
$racine = Split-Path $PSScriptRoot -Parent
Push-Location $racine
try {
  cargo run --locked --quiet -p tp-protocol --example schemas -- contracts/schemas
  pnpm --dir contracts run --silent generate
  if ($Images) { & .local/venv/Scripts/python.exe -I tools/python/fixtures/generate.py }
}
finally { Pop-Location }
