#Requires -Version 7.4
<#
.SYNOPSIS
  Essaie l'installateur sur ce compte Windows : installer, ouvrir, réinstaller, désinstaller, installer.
.DESCRIPTION
  L'application reste installée à la fin. Le catalogue de l'utilisateur est conservé à chaque étape,
  et l'essai le vérifie. Aucun droit administrateur n'est demandé.
  Bilan : .local/controle/installation.json
.EXAMPLE
  pwsh -NoProfile -File scripts/install-test.ps1
#>
[CmdletBinding()]
param([string]$Installateur)

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
$racine = Split-Path $PSScriptRoot -Parent
$version = (Get-Content (Join-Path $racine 'apps/desktop/src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json).version
if (-not $Installateur) { $Installateur = Join-Path $racine ".local/livrables/TeraPhoto-Studio-$version-installateur.exe" }
$Installateur = (Get-Item $Installateur).FullName

$dossier = Join-Path $env:LOCALAPPDATA 'TeraPhoto Studio'
$donnees = Join-Path $env:LOCALAPPDATA 'TeraPhotoStudio'
$programme = Join-Path $dossier 'teraphoto-studio.exe'
$raccourci = Join-Path $env:APPDATA 'Microsoft/Windows/Start Menu/Programs/TeraPhoto Studio.lnk'
$cle = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\TeraPhoto Studio'
$identites = 'HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Mappings'
$bilan = [ordered]@{}

function Test-Point([string]$Nom, [bool]$Bon, $Detail = '') {
  $bilan[$Nom] = [ordered]@{ bon = $Bon; detail = "$Detail" }
  '{0,-8}{1}  {2}' -f ($Bon ? 'BON' : 'ÉCHEC'), $Nom, $Detail | Write-Host
}

function Wait-Until([scriptblock]$Condition, [int]$Secondes = 20) {
  $fin = (Get-Date).AddSeconds($Secondes)
  while (-not (& $Condition)) {
    if ((Get-Date) -gt $fin) { return $false }
    Start-Sleep -Milliseconds 200
  }
  $true
}

function Get-Famille([int]$Racine) {
  $tous = Get-CimInstance Win32_Process
  $vus = [Collections.Generic.HashSet[int]]::new([int[]]@($Racine))
  do {
    $avant = $vus.Count
    foreach ($p in $tous) { if ($vus.Contains([int]$p.ParentProcessId)) { $null = $vus.Add([int]$p.ProcessId) } }
  } while ($vus.Count -gt $avant)
  $tous | Where-Object { $vus.Contains([int]$_.ProcessId) }
}

function Get-Identites {
  if (-not (Test-Path $identites)) { return @() }
  @(Get-ChildItem $identites | ForEach-Object { $_.GetValue('Moniker') } | Where-Object { $_ -eq 'TeraPhoto.Studio.ImageWorker' })
}

function Install-Programme([string]$Nom) {
  $chrono = [Diagnostics.Stopwatch]::StartNew()
  $p = Start-Process $Installateur -ArgumentList '/S' -PassThru -Wait
  $la = Wait-Until { Test-Path $programme }
  Test-Point $Nom ($p.ExitCode -eq 0 -and $la) ('{0:n1} s, code {1}' -f $chrono.Elapsed.TotalSeconds, $p.ExitCode)
}

if (Get-Process teraphoto-studio -ErrorAction Ignore | Where-Object Path -eq $programme) {
  throw 'TeraPhoto Studio est ouvert. Fermez-le, puis relancez cet essai.'
}
$compte = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
Test-Point 'sans droits administrateur' (-not $compte.IsInRole('Administrators'))

Install-Programme 'installation'
$fichiers = @(Get-ChildItem $dossier -File | ForEach-Object Name)
$attendus = 'teraphoto-studio.exe', 'tp-photo-engine.exe', 'tp-raw.dll', 'tp-ai-engine.exe', 'onnxruntime.dll',
  'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll', 'licences-tierces.txt', 'uninstall.exe'
Test-Point 'fichiers installés' (-not ($attendus | Where-Object { $_ -notin $fichiers })) ($fichiers -join ', ')
$modeles = @(Get-ChildItem (Join-Path $dossier 'modeles') -File -ErrorAction Ignore | ForEach-Object Name)
Test-Point 'modèles de la recherche des personnes' ($modeles.Count -eq 3) ($modeles -join ', ')
Test-Point 'menu Démarrer' (Test-Path $raccourci)
$fiche = Get-ItemProperty $cle
Test-Point 'fiche de Windows' ($fiche.DisplayVersion -eq $version) "$($fiche.DisplayName) $($fiche.DisplayVersion), $($fiche.Publisher)"

# Ouverture réelle, sans pilote d'essai ni dossier à part ; les connexions réseau sont relevées.
$app = Start-Process $programme -PassThru
$chrono = [Diagnostics.Stopwatch]::StartNew()
$ouverte = Wait-Until { $app.Refresh(); $app.MainWindowHandle -ne 0 }
Test-Point 'ouverture' $ouverte ('{0:n1} s' -f $chrono.Elapsed.TotalSeconds)
$connexions = [Collections.Generic.HashSet[string]]::new()
$comptes = $false
$fin = (Get-Date).AddSeconds(25)
$famille = @()
while ((Get-Date) -lt $fin) {
  $famille = @(Get-Famille $app.Id)
  $ids = $famille.ProcessId
  Get-NetTCPConnection -ErrorAction Ignore | Where-Object { $_.OwningProcess -in $ids -and $_.RemoteAddress -notin '0.0.0.0', '::' } |
    ForEach-Object { $null = $connexions.Add("$(($famille | Where-Object ProcessId -eq $_.OwningProcess).Name) $($_.RemoteAddress):$($_.RemotePort)") }
  # WebView2 ne doit pas charger sa bibliothèque de comptes Microsoft, qui se connecte seule (ADR-14).
  $comptes = $comptes -or (Get-Process -Id $ids -ErrorAction Ignore).Modules.ModuleName -contains 'oneauth.dll'
  Start-Sleep -Milliseconds 300
}
Test-Point 'aucune connexion réseau en 25 s' ($connexions.Count -eq 0) (@($connexions) -join ', ')
Test-Point 'comptes Microsoft non chargés' (-not $comptes)
Test-Point 'catalogue créé' (Test-Path (Join-Path $donnees 'catalog'))
$null = $app.CloseMainWindow()
$ferme = $app.WaitForExit(10000)
$restes = { @($famille | Where-Object { Get-Process -Id $_.ProcessId -ErrorAction Ignore | Where-Object ProcessName -eq ([IO.Path]::GetFileNameWithoutExtension($_.Name)) }) }
$propre = $ferme -and (Wait-Until { @(& $restes).Count -eq 0 })
Test-Point 'fermeture complète' $propre "$($famille.Count) programmes arrêtés"

$temoin = Join-Path $donnees 'catalog/temoin-essai.txt'
Set-Content $temoin 'témoin'
Install-Programme 'réinstallation par-dessus'
Test-Point 'données gardées après réinstallation' (Test-Path $temoin)

$avant = @(Get-Identites)
$null = Start-Process (Join-Path $dossier 'uninstall.exe') -ArgumentList '/S' -PassThru -Wait
$parti = Wait-Until { -not (Test-Path $programme) -and -not (Test-Path $cle) }
Test-Point 'désinstallation' $parti ((Test-Path $dossier) ? "reste : $((Get-ChildItem $dossier -Recurse -File).Name -join ', ')" : 'dossier retiré')
Test-Point 'raccourci retiré' (-not (Test-Path $raccourci))
Test-Point 'identité du moteur retirée' (@(Get-Identites).Count -eq 0) "avant : $($avant.Count)"
Test-Point 'données gardées après désinstallation' (Test-Path $temoin)

Install-Programme 'installation finale'
Test-Point 'catalogue retrouvé' (Test-Path $temoin)
Remove-Item $temoin

$sortie = Join-Path $racine '.local/controle/installation.json'
New-Item -ItemType Directory -Force (Split-Path $sortie) | Out-Null
[ordered]@{ date = (Get-Date -Format s); empreinte = (Get-FileHash $Installateur).Hash.ToLowerInvariant(); points = $bilan } |
  ConvertTo-Json -Depth 5 | Set-Content $sortie -Encoding utf8
$echecs = @($bilan.Values | Where-Object { -not $_.bon }).Count
"$($bilan.Count) points, $echecs échec(s)."
exit [int]($echecs -gt 0)
