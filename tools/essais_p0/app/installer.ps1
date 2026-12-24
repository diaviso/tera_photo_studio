# Installe la version d'essai pour l'utilisateur courant et consigne le resultat.
$b = Split-Path -Parent $MyInvocation.MyCommand.Path
$s = Get-ChildItem "$b\target\release\bundle\nsis\*-setup.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$id = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
$adm = $id.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$t = Get-Date
$p = Start-Process -FilePath $s.FullName -ArgumentList '/S' -Wait -PassThru
$r = @("administrateur : $adm", "code : $($p.ExitCode)", "duree : $([math]::Round(((Get-Date)-$t).TotalSeconds,1)) s")
$k = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\TeraPhoto Studio Essai' -ErrorAction SilentlyContinue
$r += "dossier : $($k.InstallLocation)"; $r += "desinstallation : $($k.UninstallString)"
$r += Get-ChildItem -Recurse -File ($k.InstallLocation.Trim('"')) | ForEach-Object { "$($_.Name) $($_.Length)" }
$r | Tee-Object "$b\installation.txt"
