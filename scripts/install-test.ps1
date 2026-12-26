#Requires -Version 7.4
<#
.SYNOPSIS
  Essaie l'installateur sur ce compte Windows : installer, ouvrir, réinstaller, désinstaller, installer.
.DESCRIPTION
  L'application reste installée à la fin. Le catalogue de l'utilisateur est conservé à chaque étape,
  et l'essai le vérifie. Aucun droit administrateur n'est demandé.
  Bilan : .local/controle/installation.json
.PARAMETER Effacement
  Essaie aussi « Supprimer les données de l'application ». Les vraies données sont d'abord mises
  de côté sous un autre nom, puis remises, même si l'essai échoue.
.EXAMPLE
  pwsh -NoProfile -File scripts/install-test.ps1
#>
[CmdletBinding()]
param([string]$Installateur, [switch]$Effacement)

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

# L'application a aussi une fenêtre technique, qui ignore exprès une fermeture et que .NET prend
# parfois pour la principale. La vraie se trouve par son titre.
Add-Type -Namespace Essai -Name Fenetre -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(IntPtr classe, string titre);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr fenetre, out uint programme);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr fenetre, uint message, IntPtr w, IntPtr l);
'@

function Get-Fenetre([int]$Programme) {
  $trouvee = [Essai.Fenetre]::FindWindowW([IntPtr]::Zero, 'TeraPhoto Studio')
  $proprietaire = 0
  $null = [Essai.Fenetre]::GetWindowThreadProcessId($trouvee, [ref]$proprietaire)
  if ($proprietaire -eq $Programme) { $trouvee } else { [IntPtr]::Zero }
}

function Close-Application([int]$Programme) {
  $null = [Essai.Fenetre]::PostMessageW((Get-Fenetre $Programme), 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
}

# Données de l'utilisateur pendant l'essai d'effacement. Le nom ne change pas : après une coupure
# de courant, le lancement suivant les retrouve.
$abri = "$donnees.mis-de-cote"

# Efface le catalogue vide de l'essai : à n'appeler que par l'essai qui vient de le créer.
function Restore-Donnees {
  if (-not (Test-Path $abri)) { return }
  if (Test-Path $donnees) { Remove-Item $donnees -Recurse -Force }
  Rename-Item $abri (Split-Path $donnees -Leaf)
}

function Test-Effacement {
  if (Test-Path $abri) { throw "Un essai précédent a laissé vos données dans $abri." }
  # L'effacement retire aussi les clés des services externes, qui ne peuvent pas être mises de côté.
  $cles = { @(cmdkey /list | Select-String 'TeraPhotoStudio/') }
  if (@(& $cles).Count -gt 0) {
    throw "Une clé de service externe est enregistrée : l'essai d'effacement la perdrait. Oubliez-la d'abord dans l'application."
  }
  $python = Join-Path $racine '.local/venv/Scripts/python.exe'
  $ailleurs = Join-Path ([IO.Path]::GetTempPath()) "teraphoto-essai-$([guid]::NewGuid().ToString('N'))"
  Rename-Item $donnees (Split-Path $abri -Leaf)
  $app = $null
  try {
    # Un catalogue neuf, dont le dossier de travail est ailleurs et contient un fichier étranger.
    $app = Start-Process $programme -PassThru
    $base = Join-Path $donnees 'catalog/catalog.sqlite'
    $null = Wait-Until { (Get-Fenetre $app.Id) -ne [IntPtr]::Zero -and (Test-Path $base) }
    Close-Application $app.Id
    $null = $app.WaitForExit(10000)
    New-Item -ItemType Directory -Force (Join-Path $ailleurs 'store'), (Join-Path $ailleurs 'jobs') | Out-Null
    Set-Content (Join-Path $ailleurs 'store/essai.tpr') 'image'
    Set-Content (Join-Path $ailleurs 'store/etranger.txt') 'à garder'
    $code = "import json,sqlite3,sys`ndb=sqlite3.connect(sys.argv[1])`n" +
      "db.execute('INSERT INTO settings(key,value_json,schema_version,updated_at) VALUES (?,?,1,0)',('work_folder',json.dumps(sys.argv[2])))`ndb.commit()"
    & $python -I -c $code $base $ailleurs
    Test-Point 'catalogue d''essai préparé' ($LASTEXITCODE -eq 0)

    $null = cmdkey /generic:TeraPhotoStudio/essai-effacement /user:essai /pass:fausse-cle-d-essai
    Test-Point 'fausse clé d''essai rangée' (@(& $cles).Count -gt 0)
    $null = Start-Process (Join-Path $dossier 'uninstall.exe') -ArgumentList '/S', '/DELETEAPPDATA' -PassThru -Wait
    $parti = Wait-Until { -not (Test-Path $programme) -and -not (Test-Path $donnees) }
    Test-Point 'données effacées sur demande' $parti
    Test-Point 'clés effacées sur demande' (@(& $cles).Count -eq 0)
    $reste = @(Get-ChildItem $ailleurs -Recurse -File -ErrorAction Ignore | ForEach-Object Name)
    Test-Point 'dossier de travail vidé, fichier étranger gardé' (($reste -join ',') -eq 'etranger.txt') ($reste -join ', ')
  }
  finally {
    if ($app -and -not $app.HasExited) { $app.Kill($true); $null = $app.WaitForExit(5000) }
    Restore-Donnees
    Remove-Item $ailleurs -Recurse -Force -ErrorAction Ignore
    if (@(& $cles).Count -gt 0) { $null = cmdkey /delete:TeraPhotoStudio/essai-effacement }
  }
  Test-Point 'vraies données remises' (Test-Path (Join-Path $donnees 'catalog'))
  Install-Programme 'installation après effacement'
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
if (Test-Path $abri) {
  # L'application a pu resservir depuis : on n'efface jamais ce qu'on n'a pas créé à l'instant.
  if (Test-Path $donnees) {
    throw "Un essai interrompu a laissé vos données dans $abri, et $donnees existe aussi. Rien n'a été touché : choisissez lequel garder."
  }
  Rename-Item $abri (Split-Path $donnees -Leaf)
  Write-Host 'Données mises de côté par un essai interrompu : remises en place.'
}
$compte = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
Test-Point 'sans droits administrateur' (-not $compte.IsInRole('Administrators'))

Install-Programme 'installation'
$fichiers = @(Get-ChildItem $dossier -File | ForEach-Object Name)
$attendus = 'teraphoto-studio.exe', 'tp-photo-engine.exe', 'tp-raw.dll', 'tp-heic.dll', 'tp-ai-engine.exe', 'onnxruntime.dll',
  'DirectML.dll', 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll', 'licences-tierces.txt', 'uninstall.exe'
Test-Point 'fichiers installés' (-not ($attendus | Where-Object { $_ -notin $fichiers })) ($fichiers -join ', ')
$modeles = @(Get-ChildItem (Join-Path $dossier 'modeles') -File -ErrorAction Ignore | ForEach-Object Name)
Test-Point 'modèles livrés' ($modeles.Count -eq 5) ($modeles -join ', ')
Test-Point 'menu Démarrer' (Test-Path $raccourci)
$fiche = Get-ItemProperty $cle
Test-Point 'fiche de Windows' ($fiche.DisplayVersion -eq $version) "$($fiche.DisplayName) $($fiche.DisplayVersion), $($fiche.Publisher)"

# Ouverture réelle, sans pilote d'essai ni dossier à part ; les connexions réseau sont relevées.
$app = Start-Process $programme -PassThru
$chrono = [Diagnostics.Stopwatch]::StartNew()
$ouverte = Wait-Until { (Get-Fenetre $app.Id) -ne [IntPtr]::Zero }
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
Close-Application $app.Id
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
if ($Effacement) {
  Test-Effacement
  Test-Point 'catalogue intact après effacement' (Test-Path $temoin)
}
Remove-Item $temoin

$sortie = Join-Path $racine '.local/controle/installation.json'
New-Item -ItemType Directory -Force (Split-Path $sortie) | Out-Null
[ordered]@{ date = (Get-Date -Format s); empreinte = (Get-FileHash $Installateur).Hash.ToLowerInvariant(); points = $bilan } |
  ConvertTo-Json -Depth 5 | Set-Content $sortie -Encoding utf8
$echecs = @($bilan.Values | Where-Object { -not $_.bon }).Count
"$($bilan.Count) points, $echecs échec(s)."
exit [int]($echecs -gt 0)
