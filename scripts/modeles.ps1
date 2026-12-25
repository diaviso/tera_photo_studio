#Requires -Version 7.4
<#
.SYNOPSIS
  Récupère le moteur de calcul et les modèles de la recherche des personnes (ADR-05, ADR-11).
.DESCRIPTION
  Chaque fichier vient de son adresse officielle, à une version fixée, et n'est gardé
  que si son empreinte est la bonne. Deux modèles de Google sont ensuite convertis ici
  (tools/models/LISEZMOI.md) : il faut alors Python 3.12. Résultat : .local/modeles/. L'application livrée
  contient ces fichiers : elle ne les télécharge jamais.
.PARAMETER Depuis
  Dossier où les fichiers se trouvent déjà ; ils sont vérifiés de la même façon.
.EXAMPLE
  pwsh -NoProfile -File scripts/modeles.ps1
#>
[CmdletBinding()]
param([string]$Depuis)

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
$racine = Split-Path $PSScriptRoot -Parent
$dossier = Join-Path $racine '.local/modeles'
New-Item -ItemType Directory -Force $dossier | Out-Null

# Convertit les originaux de Google. Le résultat est le même à l'octet près partout.
function Convert-Originaux($liste) {
  $python = Join-Path $racine '.local/venv-modeles/Scripts/python.exe'
  if (-not (Test-Path $python)) {
    & py -3.12 -m venv (Join-Path $racine '.local/venv-modeles')
    & $python -I -m pip install --quiet --require-hashes --only-binary ':all:' -r (Join-Path $racine 'tools/models/requirements.txt')
  }
  $originaux = foreach ($f in $liste | Where-Object { $_.PSObject.Properties['original'] }) {
    $original = Join-Path $dossier $f.original
    if (-not (Test-Path $original)) { Invoke-WebRequest $f.url -OutFile $original -UserAgent 'generic-client' }
    if ((Get-FileHash $original -Algorithm SHA256).Hash -ne $f.original_sha256) {
      Remove-Item $original
      throw "$($f.original) : empreinte inattendue, fichier refusé"
    }
    $original
  }
  & $python -I (Join-Path $racine 'tools/models/convert.py') @originaux $dossier
}

$liste = Get-Content (Join-Path $racine 'tools/models/files.json') -Raw | ConvertFrom-Json
foreach ($f in $liste) {
  $ici = Join-Path $dossier $f.name
  $bon = { (Test-Path $ici) -and (Get-FileHash $ici -Algorithm SHA256).Hash -eq $f.sha256 }
  if (-not (& $bon) -and -not $Depuis -and $f.PSObject.Properties['original']) {
    Convert-Originaux $liste
    if (-not (& $bon)) { throw "$($f.name) : conversion inattendue" }
  }
  elseif (-not (& $bon)) {
    $nouveau = "$ici.partiel"
    if ($Depuis) { Copy-Item (Join-Path $Depuis $f.name) $nouveau }
    else { Invoke-WebRequest $f.url -OutFile $nouveau -UserAgent 'generic-client' }
    if ($f.PSObject.Properties['entry']) {
      # Le fichier voulu est dans une archive, elle-même contrôlée.
      if ((Get-FileHash $nouveau -Algorithm SHA256).Hash -ne $f.archive_sha256) { throw "$($f.name) : archive inattendue" }
      $archive = [IO.Compression.ZipFile]::OpenRead($nouveau)
      try {
        $entree = $archive.GetEntry($f.entry)
        if (-not $entree) { throw "$($f.name) : absent de l'archive" }
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entree, $ici, $true)
      }
      finally { $archive.Dispose() }
      Remove-Item $nouveau
    }
    else { Move-Item $nouveau $ici -Force }
    if (-not (& $bon)) { Remove-Item $ici; throw "$($f.name) : empreinte inattendue, fichier refusé" }
  }
  '{0}  {1:n1} Mo  {2}' -f $f.name, ((Get-Item $ici).Length / 1MB), $f.licence
}
