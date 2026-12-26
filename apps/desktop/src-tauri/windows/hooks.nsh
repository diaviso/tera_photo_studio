; Avant d'effacer les fichiers : retirer de Windows l'identité isolée du moteur photo.
; Elle se recrée au lancement suivant ; la retirer pendant une mise à jour est sans effet.
;
; La case « Supprimer les données de l'application » n'est pas cochée d'avance : les données
; restent. Cochée, l'application vide d'abord le dossier de travail que l'utilisateur avait
; choisi ailleurs ; le désinstallateur efface ensuite le dossier de données. Jamais pendant une
; mise à jour. Les photos et les fichiers exportés ne sont jamais touchés.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ExecWait '"$INSTDIR\teraphoto-studio.exe" --uninstall --effacer'
  ${Else}
    ExecWait '"$INSTDIR\teraphoto-studio.exe" --uninstall'
  ${EndIf}
!macroend
