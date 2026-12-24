#Requires -Version 7.4
<#
.SYNOPSIS
  Vérifie les outils de développement. Ne change rien sans -Installer.
.PARAMETER Installer
  Installe ce qui appartient au projet : environnement Python local, paquets
  JavaScript, contrôle des licences, contrôle avant chaque enregistrement Git.
  Télécharge depuis PyPI, npm et crates.io, aux versions verrouillées.
#>
[CmdletBinding()]
param([switch]$Installer)

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
$racine = Split-Path $PSScriptRoot -Parent
$cargoDeny = '0.22.3'
Push-Location $racine
try {
  # Versions attendues : première version citée dans la ligne de toolchain.lock.md.
  $verrou = Get-Content toolchain.lock.md -Raw
  $attendu = { param($outil) [regex]::Match($verrou, "(?m)^\| $([regex]::Escape($outil))[^|]*\| ([\d.]+)").Groups[1].Value }
  $venv = '.local/venv/Scripts/python.exe'
  $outils = @(
    @{ Nom = 'Rust'; Attendu = & $attendu 'Rust'; Lire = { rustc --version } }
    @{ Nom = 'Node.js'; Attendu = & $attendu 'Node.js'; Lire = { node --version } }
    @{ Nom = 'pnpm'; Attendu = (Get-Content package.json -Raw | ConvertFrom-Json).packageManager.Split('@')[1]; Lire = { pnpm --version } }
    @{ Nom = 'PowerShell'; Attendu = & $attendu 'PowerShell'; Lire = { "$($PSVersionTable.PSVersion)" } }
    @{ Nom = 'Git'; Attendu = & $attendu 'Git'; Lire = { git --version } }
    @{ Nom = 'Python du projet'; Attendu = & $attendu 'Python'; Lire = { if (Test-Path $venv) { & $venv --version } } }
    @{ Nom = 'cargo-deny'; Attendu = $cargoDeny; Lire = { cargo deny --version 2>$null } }
  )
  if ($Installer) {
    $PSNativeCommandUseErrorActionPreference = $true
    if (-not (Test-Path $venv)) { py -3.12 -m venv .local/venv }
    & $venv -m pip install --quiet --disable-pip-version-check --require-hashes --only-binary ':all:' -r tools/python/requirements.txt
    pnpm install --frozen-lockfile --silent
    $PSNativeCommandUseErrorActionPreference = $false
    if ("$(cargo deny --version 2>$null)" -notmatch [regex]::Escape($cargoDeny)) {
      cargo install cargo-deny --version $cargoDeny --locked
    }
    git config core.hooksPath .githooks
  }
  $ecarts = 0
  foreach ($o in $outils) {
    $trouve = [regex]::Match("$(try { & $o.Lire } catch { '' })", '\d+(\.\d+)+').Value
    $bon = $trouve -and $o.Attendu -and ($trouve -eq $o.Attendu -or $trouve.StartsWith("$($o.Attendu)."))
    if (-not $bon) { $ecarts++ }
    '{0,-7} {1,-18} attendu {2,-10} trouvé {3}' -f ($bon ? 'BON' : 'ÉCART'), $o.Nom, $o.Attendu, ($trouve ? $trouve : 'rien')
  }
  $crochet = "$(git config core.hooksPath)" -eq '.githooks'
  if (-not $crochet) { $ecarts++ }
  '{0,-7} {1}' -f ($crochet ? 'BON' : 'ÉCART'), 'Contrôle avant chaque enregistrement Git'
  exit ([int]($ecarts -gt 0))
}
finally { Pop-Location }
