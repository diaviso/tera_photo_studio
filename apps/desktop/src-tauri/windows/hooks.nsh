; Avant d'effacer les fichiers : retirer de Windows l'identité isolée du moteur photo.
; Elle se recrée au lancement suivant ; la retirer pendant une mise à jour est sans effet.
!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\teraphoto-studio.exe" --uninstall'
!macroend
