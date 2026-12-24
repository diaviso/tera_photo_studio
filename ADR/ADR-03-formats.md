# ADR-03 — Formats et codecs
**Statut :** DÉCIDÉE · prouvée en partie le 24-12-2026 ; HEIC et WebP à tester

## Contexte
Les formats annoncés doivent être réellement testés et redistribuables. Les photos d'iPhone sont souvent en HEIC, que le kit v1.0 laissait hors du parcours principal.

## Décision
| Format | Lecture | Écriture | Moyen |
|---|---|---|---|
| JPEG, PNG, WebP | oui | oui | bibliothèques liées au worker, choisies en P0 |
| TIFF 8/16 bits RVB et gris | oui | oui | idem ; BigTIFF exigé au-delà de 4 Gio, sinon refus explicite |
| RAW | oui | non | LibRaw, en DLL séparée (double licence LGPL-2.1 / CDDL-1.0) |
| HEIC/HEIF | oui, si Windows sait le lire | non | codec de Windows (WIC) ; aucun codec HEVC livré avec l'application |
| AVIF, PSD | non en 1.0 sans codec validé | non | message clair |

- Limites de dimensions vérifiées avant calcul : WebP 16 383 px, JPEG 65 535 px par côté.
- Si l'extension HEIC de Windows est absente, l'application l'explique et n'échoue pas en silence. Les éditions « N » de Windows peuvent exiger le Media Feature Pack.
- **RAW, appareil non reconnu :** si l'appareil n'est pas dans la liste de LibRaw et que le fichier n'est pas un DNG, l'application refuse le développement et le dit. Un fichier qui s'ouvre n'est pas un fichier bien lu (voir le Canon ci-dessous).
- **TIFF à plans séparés :** à réassembler explicitement, sinon à refuser. La bibliothèque Rust ne rend pas l'image attendue sans prévenir.
- LibRaw est compilé avec libjpeg-turbo et zlib, pour les DNG compressés.

## Conséquences
La liste des appareils RAW pris en charge est produite à partir de la version de LibRaw compilée, jamais recopiée d'une brochure.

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

## Preuve encore attendue
WebP, HEIC sur une machine équipée, un CR3 d'un appareil reconnu, fichiers du titulaire (H5), rapport des licences des DLL livrées.

## Retour arrière
Chaque format est un module : un format non prouvé est désactivé et affiché comme tel.
