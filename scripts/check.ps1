#Requires -Version 7.4
<#
.SYNOPSIS
  Contrôle tout le dépôt. Sort avec le code 1 si un seul contrôle échoue.
.PARAMETER Rapide
  Contrôles de quelques secondes, lancés avant chaque enregistrement Git.
.PARAMETER EnLigne
  Ajoute les alertes de sécurité publiées, qui demandent Internet. Seules les listes
  de bibliothèques publiques sont envoyées, jamais le code ni les images.
.EXAMPLE
  pwsh -NoProfile -File scripts/check.ps1
#>
[CmdletBinding()]
param([switch]$Rapide, [switch]$EnLigne)

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
$racine = Split-Path $PSScriptRoot -Parent
$python = Join-Path $racine '.local/venv/Scripts/python.exe'

# Groupe : les contrôles d'un même groupe se suivent, les groupes tournent ensemble.
$controles = @(
  @{ Groupe = 'depot'; Nom = 'Documents'; Rapide = $true; Outil = $python; Args = @('-I', 'tools/python/checks/docs.py') }
  @{ Groupe = 'depot'; Nom = 'Images de test conformes'; Rapide = $true; Outil = $python; Args = @('-I', 'tools/python/checks/fixtures.py') }
  @{ Groupe = 'depot'; Nom = 'Secrets et données personnelles'; Rapide = $true; Outil = $python; Args = @('-I', 'tools/python/checks/leaks.py') }
  @{ Groupe = 'depot'; Nom = 'Secrets, historique compris'; Outil = $python; Args = @('-I', 'tools/python/checks/leaks.py', '--history') }
  @{ Groupe = 'python'; Nom = 'Outils Python : analyse'; Rapide = $true; Outil = $python; Args = @('-I', '-m', 'ruff', 'check', '--no-cache', '--quiet', 'tools/python', 'tools/models') }
  @{ Groupe = 'python'; Nom = 'Outils Python : format'; Rapide = $true; Outil = $python; Args = @('-I', '-m', 'ruff', 'format', '--no-cache', '--check', '--quiet', 'tools/python', 'tools/models') }
  @{ Groupe = 'python'; Nom = 'Contrôles éprouvés sur des erreurs'; Outil = $python; Args = @('-I', 'tools/python/checks/selftest.py') }
  @{ Groupe = 'images'; Nom = 'Images de test refaites à l''identique'; Outil = $python; Args = @('-I', 'tools/python/fixtures/generate.py', '--check') }
  @{ Groupe = 'images'; Nom = 'Images de test relues'; Outil = $python; Args = @('-I', 'tools/python/fixtures/verify.py') }
  @{ Groupe = 'rust'; Nom = 'Rust : format'; Rapide = $true; Outil = 'cargo'; Args = @('fmt', '--all', '--check') }
  @{ Groupe = 'rust'; Nom = 'Rust : analyse'; Outil = 'cargo'; Args = @('clippy', '--locked', '--offline', '--workspace', '--all-targets', '--quiet', '--', '-D', 'warnings') }
  @{ Groupe = 'rust'; Nom = 'Rust : tests et schémas à jour'; Outil = 'cargo'; Args = @('test', '--locked', '--offline', '--workspace', '--quiet') }
  @{ Groupe = 'licences'; Nom = 'Rust : licences et origines'; Outil = 'cargo'; Args = @('deny', '--offline', '--log-level', 'error', 'check', 'licenses', 'bans', 'sources') }
  @{ Groupe = 'licences'; Nom = 'JavaScript : licences'; Outil = 'pwsh'; Args = @('-NoProfile', '-Command', "pnpm licenses list --json --recursive | & '$python' -I tools/python/checks/npm_licenses.py; exit `$LASTEXITCODE") }
  @{ Groupe = 'typescript'; Nom = 'TypeScript : types à jour et exemples'; Outil = 'pwsh'; Args = @('-NoProfile', '-Command', 'pnpm --dir contracts run --silent check; exit $LASTEXITCODE') }
  @{ Groupe = 'interface'; Nom = 'Interface : analyse, types, textes, contrastes'; Rapide = $true; Outil = 'pwsh'; Args = @('-NoProfile', '-Command', 'pnpm --dir apps/desktop run --silent check; exit $LASTEXITCODE') }
  @{ Groupe = 'reseau'; Nom = 'Rust : alertes de sécurité'; EnLigne = $true; Outil = 'cargo'; Args = @('deny', '--log-level', 'error', 'check', 'advisories') }
  @{ Groupe = 'reseau'; Nom = 'JavaScript : alertes de sécurité'; EnLigne = $true; Outil = 'pwsh'; Args = @('-NoProfile', '-Command', 'pnpm audit --audit-level low; exit $LASTEXITCODE') }
) | Where-Object {
  $lent = -not $_['Rapide']
  if ($_['EnLigne']) { $EnLigne } else { -not ($Rapide -and $lent) }
}

$debut = Get-Date
$resultats = $controles | Group-Object { $_.Groupe } | ForEach-Object -ThrottleLimit 7 -Parallel {
  Set-Location $using:racine
  $env:PYTHONIOENCODING = 'utf-8'
  $env:CARGO_TERM_COLOR = 'never'
  [Console]::OutputEncoding = [Text.UTF8Encoding]::new()
  foreach ($c in $_.Group) {
    $chrono = [Diagnostics.Stopwatch]::StartNew()
    if (-not (Get-Command $c.Outil -ErrorAction Ignore)) {
      $etat = 'ABSENT'
      $texte = "Outil introuvable. Lancer : pwsh -NoProfile -File scripts/setup.ps1 -Installer"
    }
    else {
      $arguments = $c.Args
      $texte = (& $c.Outil @arguments 2>&1 | ForEach-Object { "$_" }) -join "`n"
      $etat = if ($LASTEXITCODE -eq 0) { 'BON' } else { 'ÉCHEC' }
    }
    [pscustomobject]@{ Nom = $c.Nom; Etat = $etat; Secondes = [math]::Round($chrono.Elapsed.TotalSeconds, 1); Texte = $texte }
  }
}

# Un contrôle qui n'aurait rien rendu compte comme un échec.
$tous = foreach ($c in $controles) {
  $r = $resultats | Where-Object Nom -EQ $c.Nom
  if ($r) { $r } else { [pscustomobject]@{ Nom = $c.Nom; Etat = 'ÉCHEC'; Secondes = 0; Texte = 'Aucun résultat.' } }
}
$mauvais = @($tous | Where-Object Etat -NE 'BON')

foreach ($r in $tous) {
  '{0,-7} {1,-42} {2,6:n1} s' -f $r.Etat, $r.Nom, $r.Secondes
  if ($r.Etat -ne 'BON') { ($r.Texte -split "`n" | Select-Object -Last 40 | ForEach-Object { "        $_" }) }
}

$dossier = Join-Path $racine '.local/controle'
New-Item -ItemType Directory -Force $dossier | Out-Null
[ordered]@{
  date      = $debut.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  revision  = "$(git -C $racine rev-parse --short HEAD)"
  modifie   = [bool](git -C $racine status --porcelain)
  systeme   = [Environment]::OSVersion.VersionString
  mode      = if ($Rapide) { 'rapide' } elseif ($EnLigne) { 'complet, en ligne' } else { 'complet' }
  verdict   = if ($mauvais) { 'FAIL' } else { 'PASS' }
  controles = @($tous | Select-Object Nom, Etat, Secondes, Texte)
} | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $dossier 'dernier.json') -Encoding utf8

$duree = ((Get-Date) - $debut).TotalSeconds
"`n{0} contrôles, {1} échec(s), {2:n0} s. Rapport : .local/controle/dernier.json" -f @($tous).Count, $mauvais.Count, $duree
exit ([int]($mauvais.Count -gt 0))
