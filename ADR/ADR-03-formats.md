# ADR-03 — Formats et codecs
**Statut :** DÉCIDÉE · prouvée en partie le 25-12-2026 ; HEIC bloqué sur cet ordinateur

## Contexte
Les formats annoncés doivent être réellement testés et redistribuables. Les photos d'iPhone sont souvent en HEIC, que le kit v1.0 laissait hors du parcours principal.

## Décision
| Format | Lecture | Écriture | Moyen |
|---|---|---|---|
| JPEG, PNG | oui | oui | bibliothèques liées au worker |
| WebP | oui, sauf animé | sans perte seulement, en 8 bits | idem |
| TIFF 8/16 bits RVB et gris | oui, BigTIFF compris | oui ; 4 Gio au plus, sinon refus explicite | idem |
| RAW | oui, selon l'appareil | non | LibRaw 0.22.2, en DLL séparée, sous licence CDDL-1.0 |
| HEIC/HEIF | **pas encore fait** ; prévu si Windows sait le lire | non | codec de Windows (WIC) ; aucun codec HEVC livré avec l'application |
| AVIF, PSD | non en 1.0 sans codec validé | non | message clair |

- Limites de dimensions vérifiées avant calcul : WebP 16 383 px, JPEG 65 535 px par côté.
- Si l'extension HEIC de Windows est absente, l'application l'explique et n'échoue pas en silence. Les éditions « N » de Windows peuvent exiger le Media Feature Pack.
- **RAW, appareil non reconnu :** si l'appareil n'est pas dans la liste de LibRaw et que le fichier n'est pas un DNG, l'application refuse le développement et le dit. Un fichier qui s'ouvre n'est pas un fichier bien lu (voir le Canon ci-dessous). Un capteur à quatre couleurs est refusé aussi.
- **CMJN** (depuis la 0.9) : JPEG et TIFF lus seulement avec leur profil intégré, refusés sinon. Un JPEG CMJN sans marqueur Adobe, un TIFF CMJN compressé en JPEG ou avec d'autres encres sont refusés aussi.
- **TIFF refusés :** à plans séparés, à palette, à nombres décimaux. D'un TIFF de plusieurs pages, seule la première est lue, sans avertissement.
- **Licence de LibRaw :** elle est offerte sous LGPL-2.1 ou CDDL-1.0, au choix. CDDL-1.0 est retenue ([ADR-16](ADR-16-retouche-0.3.md)).
- LibRaw est compilé par `scripts/libraw.ps1` avec libjpeg-turbo 3.2.2 et zlib 1.3.2, pour les DNG compressés. Les trois sont dans la même DLL, sans modification, depuis des sources vérifiées. Leurs licences sont livrées avec l'application.

## Conséquences
La liste des appareils RAW pris en charge vient de la version de LibRaw compilée, jamais d'une brochure.

## Résultat de E3, partie formats (24-12-2026)
LibRaw 0.22.2 compilé ici en DLL séparée (1,15 Mo). Fichiers réels CC0 de raw.pixls.us, empreintes vérifiées.

| Fichier | Résultat |
|---|---|
| Canon CR2, Nikon NEF, Panasonic RW2, Olympus ORF, Pentax PEF, Leica DNG | lus, couleurs plausibles |
| Fujifilm RAF (X-T30 III, absent de la liste) | lu, couleurs plausibles ; 0,5 % des pixels diffèrent d'une autre compilation de LibRaw |
| Sony ARW (UMC-R10C) | lu, couleurs plausibles |
| DNG iPhone 12 Pro, Pixel 7 Pro, Galaxy S23 Ultra | lus, couleurs plausibles |
| **Canon CR3 (EOS R6 Mark III, absent de la liste)** | **s'ouvre, mais image magenta : niveaux de noir faux** |
| **Sony ARW (A7 V, absent de la liste)** | **refusé par LibRaw** |

- TIFF écrits par Python (LZW, tuiles, gros-boutiste, BigTIFF) : lus sans écart. Plans séparés : non conformes.
- **HEIC : bloqué sur cette machine.** Windows n'a pas les extensions nécessaires. Il en faut deux : images HEIF, gratuite, et vidéo HEVC, affichée 0,99 $ par le support de Microsoft. L'application devra l'expliquer.

## Résultat de P3 (25-12-2026)
Les mêmes 13 fichiers RAW, lus cette fois par le moteur de l'application (`workers/image_worker/tests/raw.rs`).

| Fichiers | Résultat |
|---|---|
| Canon EOS Kiss F, Nikon D2Xs, Panasonic DC-FZ83, Olympus SP550UZ, Pentax K-r, Leica M8, Sony UMC-R10C, Galaxy S23 Ultra, iPhone 12 Pro, Pixel 7 Pro | 10 lus et développés |
| Canon EOS R6 Mark III, Fujifilm X-T30 III, Sony ILCE-7M5 (A7 V) | 3 refusés avec un message, comme décidé : absents de la liste de LibRaw 0.22.2 |

- Les essais vérifient l'ouverture, la taille et une luminosité moyenne raisonnable. Ils ne comparent pas les couleurs à celles du logiciel de la marque.
- La DLL n'est chargée que si son empreinte est celle fixée à la construction. Remplacée, elle est refusée.
- TIFF 8 et 16 bits, PNG 16 bits et WebP écrits, puis relus : identiques, en sRGB, Display P3 et Adobe RGB, et en ProPhoto pour les 16 bits.
- WebP avec perte, sans perte et transparent : lus. Animé : refusé.
- HEIC : BLOCKED. Cet ordinateur a Windows N, sans les codecs. Ni la lecture ni son message détaillé ne sont écrits ; l'application répond que le format n'est pas pris en charge.

## Preuve encore attendue
HEIC sur une machine équipée, un CR3 et un RAF d'appareils reconnus, fichiers du titulaire (H5).

## Retour arrière
Chaque format est un module : un format non prouvé est désactivé et affiché comme tel.
