# Images de test

Toutes les images de `images/` sont **calculées** par `tools/python/fixtures/generate.py`. Aucune photo, aucune personne. [manifest.json](manifest.json) donne pour chacune son empreinte, son contenu, les tests qu'elle sert et le comportement attendu :

- `open` : doit s'ouvrir correctement ;
- `refuse` : doit être refusée proprement ;
- `open_or_refuse` : doit être lue juste ou refusée, jamais lue de travers ;
- `data` : fichier de référence, pas une image.

| Dossier | Contenu |
|---|---|
| `tonal/`, `colour/` | valeurs 16 bits, 24 couleurs connues dans quatre espaces, profils ICC |
| `geometry/`, `orientation/` | tailles extrêmes, traits fins, transparence, huit orientations, position GPS fictive |
| `quality/` | décor net, puis réduit, bruité ou compressé, pour mesurer un gain réel |
| `protection/` | zone protégée dessinée, son masque, et une copie altérée d'un seul bit |
| `tiff/`, `webp/` | variantes de TIFF ; WebP avec et sans perte, transparent, tourné, animé |
| `heic/` | fichiers bâtis comme ceux d'un iPhone : mosaïque, huit sens, Display P3, 10 bits, une recadrée, et quatre à refuser |
| `hostile/` | fichiers coupés, abîmés ou piégés |

## Ce qui n'est pas dans le dépôt
[external.json](external.json) liste les 13 fichiers RAW réels, libres (CC0), avec leur adresse et leur empreinte. `tools/libraw/fichiers.py` les télécharge dans `.local/raw/` et vérifie leur empreinte. Trois viennent d'appareils que le lecteur ne reconnaît pas : l'application doit les refuser. Les portraits réels restent hors du dépôt : ces images de test vérifient le contrôle pixel à pixel, **pas** la détection des visages.

## Commandes
```powershell
pwsh -NoProfile -File scripts/generate.ps1 -Images
```
Un lot de 500 images différentes, avec doublons, se fabrique dans un dossier vide :
```powershell
.local/venv/Scripts/python.exe -I tools/python/fixtures/generate.py --lot 500 .local/lot500
```
