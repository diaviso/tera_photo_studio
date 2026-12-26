# ADR-26 — Lire les photos HEIC des iPhone
**Statut :** DÉCIDÉE · révisée et prouvée sur des fichiers calculés le 26-12-2026 · lecteur gardé dans la copie offerte : accord du titulaire le 26-12-2026

## Contexte
L'ami à qui l'application est destinée travaille avec des photos d'iPhone. Elles sont en HEIC : un fichier au format HEIF, dont l'image est une mosaïque de tuiles comprimées en HEVC.

La première décision du jour confiait les pixels à deux extensions du Microsoft Store, dont une payante. Le titulaire ne l'achètera pas. L'essai du lecteur de Microsoft avec l'extension gratuite, sur des fichiers comprimés en AV1, a montré deux défauts :
- toutes nos mosaïques sont refusées, alors qu'un autre lecteur les ouvre ;
- les couleurs sont décalées, jusqu'à une vingtaine de niveaux sur 255 : la description des couleurs contenue dans le fichier n'est pas suivie.

Rien ne prouve que le HEVC aurait les mêmes défauts, mais rien ne permettait de le vérifier ici.

## Décisions

### 1. L'application contient son lecteur : libde265
C'est un décodeur HEVC libre et gratuit, version 1.1.3. Il est compilé par `scripts/heic.ps1` depuis ses sources officielles, à une version fixée et contrôlée. C'est un fichier à part, `tp-heic.dll`, de 0,5 Mo. Il n'y a plus rien à installer ni à acheter, et les Windows « N » conviennent aussi.

### 2. Notre code fait le reste
`crates/heif` lit la structure du fichier : taille, sens, recadrage, profil, date, légende et place des tuiles. Chaque longueur est vérifiée. Il assemble les tuiles, convertit les couleurs et redresse la photo. libde265 ne fait que décompresser les tuiles. Le sens répété dans l'EXIF est ignoré, comme le veut la norme.

### 3. Tout se passe dans le moteur isolé
libde265 a déjà eu des failles, corrigées depuis. Un fichier piégé reste enfermé : il n'atteint ni vos dossiers ni Internet. L'original n'est jamais modifié.

### 4. La licence est respectée
libde265 est sous LGPL-3.0. L'application livre donc son texte et l'adresse de ses sources. Elle permet aussi de remplacer `tp-heic.dll` par une autre version 1.x : c'est le seul fichier livré dont l'empreinte n'est pas imposée. Le diagnostic dit s'il a été remplacé.

### 5. Une photo incomplète est refusée
Si une tuile est abîmée, la photo n'est pas montrée avec un trou.

### 6. Refusés, avec un message
Une image transparente et des couleurs HDR : les lire donnerait une image fausse. L'AVIF reste refusé.

## Les brevets
Le HEVC est couvert par des brevets, distincts de la licence de libde265. L'[ADR-03](ADR-03-formats.md) interdisait pour cela d'en livrer un décodeur. Ce que disent les pages des deux groupements de brevets, lues le 26-12-2026 :
- [Access Advance](https://accessadvance.com/topic-what-do-we-license/) demande une redevance pour les logiciels HEVC vendus à part d'un appareil. Ces pages ne disent rien d'un logiciel donné.
- Le [barème Via LA](https://www.via-la.com/licensing-2/hevc-vvc/hevc-vvc-license-fees) affiche 0 $ pour les 100 000 premiers exemplaires de l'année, pour qui a pris une licence.

Une copie offerte à une seule personne présente donc un risque faible, mais pas nul. Ce n'est pas un avis juridique. Le titulaire, informé de ce risque, a accepté le 26-12-2026 de garder le lecteur dans la version remise à son ami. **Il faudrait revoir ce point avant toute vente ou publication de l'installateur.** Le dépôt public ne contient que le script de construction, pas le décodeur.

Sans `tp-heic.dll`, l'application fonctionne : elle refuse les HEIC avec un message. L'iPhone peut alors enregistrer en JPEG : Réglages, Appareil photo, Formats, « Le plus compatible ».

## Ce qui n'est pas repris
- La carte de lumière HDR des iPhone et la carte de profondeur du mode Portrait : la photo ordinaire est lue, sans elles.
- La courte vidéo d'une Live Photo, qui est un autre fichier.
- L'écriture en HEIC.

## Preuves au 26-12-2026
| Point | Résultat |
|---|---|
| 8 sens, avec et sans mosaïque | justes ; 1 niveau d'écart au plus sur 255, dans les aplats |
| Couleurs Display P3, par profil ou par code, en 8 et 10 bits | justes ; 2,4 niveaux d'écart au plus |
| Comparaison avec libheif : couleurs entières ou réduites, gris, quatre conversions de couleur, tailles impaires | identiques en couleurs entières et en gris ; sinon 1,4 à 2,7 niveaux en moyenne, car nos couleurs réduites sont adoucies, ce qui les rapproche de l'original |
| Photo recadrée | la partie coupée ne réapparaît pas |
| Fichier coupé à chaque octet, ou un octet changé partout | aucun arrêt ; jamais de photo incomplète pour un fichier coupé |
| 1,5 million de fichiers aux octets changés au hasard | aucun arrêt ; 4 ms au plus par fichier |
| Temps de lecture, sur le PC du titulaire | 0,07 s pour 12 millions de pixels, 0,26 s pour 48 millions |
| Import dans le moteur isolé, puis agrandissement et export | bon |
| Vraie photo d'iPhone | **à faire** : aucune sur cet ordinateur |

Essais : `crates/heif/tests/heif.rs`, `workers/image_worker/tests/heic.rs`, `an_iphone_photo_opens_or_the_import_says_why`, `a_false_heic_reader_is_harmless`, et `iphone` dans la fenêtre.

## Retour arrière
Ne plus livrer `tp-heic.dll` : les HEIC sont de nouveau refusés avec un message. Rien d'autre n'en dépend.
