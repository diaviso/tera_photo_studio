# Code des essais P0

Code **jetable** : il sert à refaire les mesures, pas à construire le produit. Résultats et conclusions dans les [ADR](../../ADR/README.md).

| Dossier | Expérience |
|---|---|
| `app/` | E1, E2, E8 : application d'essai, installateur, test automatique de la fenêtre |
| `e3/` | E3 : TIFF et PNG 16 bits, profils de couleur, RAW |
| `e4/` | E4 : même modèle sur processeur, NVIDIA et Intel |
| `e5/` | E5 : lancement isolé et tentatives d'accès |
| `e6/` | E6 : raccord entre visage et décor, détection des personnes |

Photos, fichiers RAW, modèles et DLL ne sont pas dans le dépôt. Les scripts les attendent dans `.local/`, à la racine. Les sources et licences des fichiers RAW sont dans `e3/raw_sources*.json`, celles des photos dans `e6/photos_sources.json`.
