#Requires -Version 7.4
<#
.SYNOPSIS
  Construit le lecteur RAW : LibRaw, en DLL séparée (ADR-03).
.DESCRIPTION
  Prend les sources officielles aux versions fixées ci-dessous, vérifie leur
  empreinte, puis compile. Résultat : .local/libraw/tp-raw.dll. Sans ce fichier,
  l'application fonctionne mais ne lit pas les RAW, et le dit.
.EXAMPLE
  pwsh -NoProfile -File scripts/libraw.ps1
#>
[CmdletBinding()]
param()

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
$racine = Split-Path $PSScriptRoot -Parent
$dossier = Join-Path $racine '.local/libraw'
$sources = Join-Path $dossier 'sources'

$projets = @(
  @{ Nom = 'LibRaw'; Etiquette = '0.22.2'; Url = 'https://github.com/LibRaw/LibRaw.git'
     Commit = 'b93f6e45c194f5df9b02a43b1af9a54b4f41f33f' }
  @{ Nom = 'libjpeg-turbo'; Etiquette = '3.2.2'; Url = 'https://github.com/libjpeg-turbo/libjpeg-turbo.git'
     Commit = '1c00544ba99ec151c3f4aa3c93c099f9079950cc' }
  @{ Nom = 'zlib'; Etiquette = 'v1.3.2'; Url = 'https://github.com/madler/zlib.git'
     Commit = 'da607da739fa6047df13e66a2af6b8bec7c2a498' }
)
New-Item -ItemType Directory -Force $sources | Out-Null
foreach ($p in $projets) {
  $ici = Join-Path $sources $p.Nom
  if (-not (Test-Path $ici)) {
    git clone --quiet -c advice.detachedHead=false --depth 1 --branch $p.Etiquette $p.Url $ici
  }
  $lu = git -C $ici rev-parse HEAD
  if ($lu -ne $p.Commit) { throw "$($p.Nom) : version inattendue ($lu)" }
  if (git -C $ici status --porcelain) { throw "$($p.Nom) : sources modifiées" }
}

$outils = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
if (-not $outils) { throw 'Visual Studio Build Tools absent' }
$variables = cmd /c "`"$outils\VC\Auxiliary\Build\vcvars64.bat`" >nul && set"
foreach ($v in $variables) {
  if ($v -match '^(PATH|INCLUDE|LIB|LIBPATH)=(.*)$') { Set-Item "Env:$($Matches[1])" $Matches[2] }
}
$cmake = "$outils\Common7\IDE\CommonExtensions\Microsoft\CMake"
$env:PATH = "$cmake\CMake\bin;$cmake\Ninja;$env:PATH"
$commun = '-G', 'Ninja', '-DCMAKE_BUILD_TYPE=Release', '-DCMAKE_C_COMPILER=cl', '-DCMAKE_CXX_COMPILER=cl', '--log-level=ERROR', '-Wno-dev'

Write-Host '1/2  libjpeg-turbo'
$jpeg = Join-Path $dossier 'jpeg'
cmake -S "$sources/libjpeg-turbo" -B "$dossier/build-jpeg" @commun "-DCMAKE_INSTALL_PREFIX=$jpeg" `
  -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded -DCMAKE_POLICY_DEFAULT_CMP0091=NEW -DWITH_CRT_DLL=OFF `
  -DENABLE_SHARED=OFF -DWITH_TURBOJPEG=OFF -DWITH_TOOLS=OFF -DWITH_TESTS=OFF -DWITH_SIMD=OFF | Out-Null
cmake --build "$dossier/build-jpeg" --target install --parallel 8 | Out-Null
Write-Host '2/2  LibRaw'
cmake -S "$racine/tools/libraw" -B "$dossier/build-raw" @commun "-DSOURCES=$($sources.Replace('\', '/'))" "-DJPEG=$($jpeg.Replace('\', '/'))" | Out-Null
cmake --build "$dossier/build-raw" --parallel 8 | Out-Null
$dll = Copy-Item "$dossier/build-raw/tp-raw.dll" "$dossier/tp-raw.dll" -PassThru
'{0}  {1:n2} Mo  sha256 {2}' -f $dll.Name, ($dll.Length / 1MB), (Get-FileHash $dll).Hash.ToLowerInvariant()
