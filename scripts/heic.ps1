#Requires -Version 7.4
<#
.SYNOPSIS
  Construit le lecteur HEIC : libde265, en DLL séparée (ADR-26).
.DESCRIPTION
  Prend les sources officielles à la version fixée ci-dessous, vérifie leur
  empreinte, puis compile. Résultat : .local/libde265/tp-heic.dll. Sans ce fichier,
  l'application fonctionne mais ne lit pas les photos HEIC, et le dit.
.EXAMPLE
  pwsh -NoProfile -File scripts/heic.ps1
#>
[CmdletBinding()]
param()

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
$racine = Split-Path $PSScriptRoot -Parent
$dossier = Join-Path $racine '.local/libde265'
$ici = Join-Path $dossier 'sources/libde265'
$attendu = 'ba62bf4cfb3242f3bf0a45617ff09e35236e4d82'

if (-not (Test-Path $ici)) {
  New-Item -ItemType Directory -Force (Split-Path $ici) | Out-Null
  git clone --quiet -c advice.detachedHead=false --depth 1 --branch v1.1.3 https://github.com/strukturag/libde265.git $ici
}
$lu = git -C $ici rev-parse HEAD
if ($lu -ne $attendu) { throw "libde265 : version inattendue ($lu)" }
if (git -C $ici status --porcelain) { throw 'libde265 : sources modifiées' }

$outils = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
if (-not $outils) { throw 'Visual Studio Build Tools absent' }
$variables = cmd /c "`"$outils\VC\Auxiliary\Build\vcvars64.bat`" >nul && set"
foreach ($v in $variables) {
  if ($v -match '^(PATH|INCLUDE|LIB|LIBPATH)=(.*)$') { Set-Item "Env:$($Matches[1])" $Matches[2] }
}
$cmake = "$outils\Common7\IDE\CommonExtensions\Microsoft\CMake"
$env:PATH = "$cmake\CMake\bin;$cmake\Ninja;$env:PATH"

# La bibliothèque seule : ni programmes d'exemple, ni encodeur.
cmake -S $ici -B "$dossier/build" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_COMPILER=cl -DCMAKE_CXX_COMPILER=cl `
  --log-level=ERROR -Wno-dev -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded `
  -DBUILD_SHARED_LIBS=ON -DENABLE_DECODER=OFF -DENABLE_ENCODER=OFF -DENABLE_SDL=OFF | Out-Null
cmake --build "$dossier/build" --parallel 8 | Out-Null
$faite = Get-ChildItem "$dossier/build" -Recurse -Filter '*de265.dll' | Select-Object -First 1
$dll = Copy-Item $faite.FullName "$dossier/tp-heic.dll" -PassThru
'{0}  {1:n2} Mo  sha256 {2}' -f $dll.Name, ($dll.Length / 1MB), (Get-FileHash $dll).Hash.ToLowerInvariant()
