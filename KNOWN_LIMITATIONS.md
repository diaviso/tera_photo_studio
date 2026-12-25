# Limites connues

Version 0.2, 25 décembre 2026. Ce que l'application ne fait pas, ou fait à moitié. Les fonctions des étapes suivantes sont dans le [plan](docs/16_PLAN_IMPLEMENTATION.md).

## Installation
| Limite | Conséquence | Prévu |
|---|---|---|
| Installateur non signé | Windows affiche « Éditeur inconnu » | signature avant la 1.0 (ADR-08) |
| WebView2 n'est pas inclus | s'il manque, l'installateur le télécharge chez Microsoft ; il est déjà présent sur Windows 11 | version hors connexion en P9 |
| Pas de mise à jour automatique | réinstaller par-dessus ; les photos importées restent | P9 |
| Essayée sur un seul ordinateur, Windows 11 | comportement inconnu ailleurs | P9 |
| L'absence de connexion dépend de réglages de WebView2, que Microsoft met à jour seul | une mise à jour pourrait rouvrir un contact avec Microsoft | contrôle à chaque version (ADR-14) |
| Non essayée : compte Windows standard séparé, installation sans Internet, disque plein, photos sur un dossier réseau | comportement non garanti dans ces cas | avant toute diffusion |

## Photos
| Limite | Conséquence | Prévu |
|---|---|---|
| JPEG et PNG seulement | TIFF, WebP, HEIC (iPhone) et RAW sont refusés avec un message | P3 et P7 |
| JPEG pour l'imprimerie (CMJN) refusé | message « Format pas encore pris en charge » | P3 |
| Fichier de 1 Go au plus, résultat de 250 millions de pixels au plus | au-delà, la photo n'est pas traitée et la raison est affichée | P5 |

## Photothèque
| Limite | Conséquence | Prévu |
|---|---|---|
| Flou, lumière et ressemblance sont estimés par calcul | une photo volontairement floue ou sombre est signalée à tort ; rien n'est écarté tout seul | suggestions expliquées en P6 |
| Les scènes proches ne sont pas regroupées, sauf les rafales | deux photos du même lieu prises à quelques minutes restent séparées | P6 |
| La restauration d'une sauvegarde se fait à la main | suivre le [guide](GUIDE_TITULAIRE.md) | P9 |
| Une sauvegarde ne contient pas les photos | copier aussi ses dossiers de photos sur un autre disque | - |
| « Annuler » ne vaut que jusqu'à la fermeture | après une réouverture, corriger à la main | - |
| Le dossier des images de travail doit être sur un disque NTFS | une clé USB en FAT32 ou exFAT est refusée, avec un message | - |
| Étoiles et étiquettes restent dans le catalogue | elles ne sont pas écrites dans les fichiers, ni lues par un autre logiciel | P3 |

## Résultat
| Limite | Conséquence | Prévu |
|---|---|---|
| Agrandissement sans IA | plus grand et net, mais aucun détail nouveau | P5 |
| Aucun visage n'est détecté | tout est traité sans IA, donc sans risque pour les visages ; l'interface ne dit pas « visages protégés » | P4 |
| Pas de réglage de lumière ni de couleur | - | P3 |
| Aperçu en couleurs sRGB | un écran à couleurs étendues n'est pas exploité ; le fichier exporté peut garder ses couleurs d'origine | P3 |
| Calcul sur le processeur seulement | la carte graphique ne sert pas encore | P5 |
| Images de travail limitées à 30 % de la place libre, de 2 à 60 Go, sauf autre choix dans les réglages | un ancien résultat peut être recalculé au moment de l'export, à l'identique | - |

## Licences
11 bibliothèques sur 266 ne fournissent pas de fichier de licence dans leur paquet. Leur licence est connue et citée dans `licences-tierces.txt`, sans son texte. À compléter avant toute diffusion.
