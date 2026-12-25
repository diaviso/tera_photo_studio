# Conversion maison des modèles de MediaPipe

## Pourquoi
Google publie ces deux modèles au format `.tflite` ; l'application lit le format ONNX. Les premières conversions venaient d'inconnus. Celles-ci sont faites ici, à partir des fichiers officiels, et chacun peut les refaire à l'octet près.

| Fichier produit | Rôle | SHA-256 |
|---|---|---|
| `blaze_face_full_range.onnx` | visages | `c194fd330a1b369664c2036805b0a31b96ef7d3bea0ced45da52906cfc554d0c` |
| `selfie_multiclass_256x256.onnx` | parties de la tête | `4183657e28e9b1226015e3a28386bffa510aa9aeb13afb7b726dd76f15451fe5` |

## Comment refaire
Windows x64, Python 3.12, depuis la racine du dépôt. Les fichiers officiels se trouvent chez Google : [visages](https://huggingface.co/litert-community/MediaPipe-FaceDetector-BlazeFace-Full-Range/resolve/6bc74b6a14695b84caafcfb763b14ee633f02f60/blaze_face_full_range.tflite), [parties de la tête](https://huggingface.co/litert-community/MediaPipe-ImageSegmenter-Selfie-Multiclass/resolve/c7b7e9e0f1e73c10a12114379077b5257e60c25c/selfie_multiclass_256x256.tflite).

```powershell
py -3.12 -m venv .local/venv-modeles
$py = '.local/venv-modeles/Scripts/python.exe'
& $py -I -m pip install --require-hashes --only-binary ':all:' -r tools/models/requirements.txt
& $py -I tools/models/convert.py <visages.tflite> <parties.tflite> <dossier de sortie>
& $py -I tools/models/compare.py <original.tflite> <conversion.onnx> --durees
```

`convert.py` refuse un fichier dont l'empreinte est inconnue, et n'écrit rien si le résultat n'a pas l'empreinte ci-dessus.

## La voie choisie
`tf2onnx` 1.18.0 exige TensorFlow sans le déclarer : 375 Mo, plus une douzaine d'autres paquets. Les deux modèles n'emploient que 15 sortes d'opérations. `convert.py` les traduit donc une par une ; le format est lu avec le code de Google (`ai-edge-litert`). Une opération ou un réglage non prévu arrête la conversion.

## Résultats du 25-12-2026
ONNX Runtime 1.24.4, processeur, 25 images calculées, dont 5 avec un visage dessiné. Écart avec le fichier de Google exécuté par le moteur de Google.

| Version | Zones, en pixels | Notes des visages | Parties de la tête |
|---|---|---|---|
| Conversion maison, maximum | 3,7e-4 | 3,7e-5 | 1,8e-4 |
| Conversion maison, moyenne | 7,6e-6 | 2,3e-6 | 1,9e-6 |
| Conversion des inconnus, maximum | 3,7e-4 | 3,7e-5 | 1,8e-4 |
| Google sans son accélérateur, maximum | 3,3e-4 | 1,7e-5 | 1,7e-4 |

Les maximums dépassent un peu 1e-4 : ce sont des arrondis. Le même fichier dans deux réglages du moteur de Google s'écarte autant. L'effet est nul en pratique : moins d'un millième de pixel, et un pixel sur 1 638 400 change de classe. Les conversions des inconnus étaient justes.

Durée médiane, versions alternées, réglages de l'application :

| Version | Visages, 1 fil | Visages, 6 fils | Tête, 1 fil | Tête, 6 fils |
|---|---|---|---|---|
| Maison | 2,97 ms | 1,56 ms | 70,8 ms | 20,4 ms |
| Inconnus | 3,15 ms | 1,57 ms | 73,5 ms | 22,8 ms |
| Google | 4,50 ms | 2,54 ms | 135 ms | 30,7 ms |

L'ordinateur servait à d'autres travaux : un premier passage était jusqu'à deux fois plus lent pour toutes les versions. Seule la comparaison entre versions compte.

## Limites
- Essais sur des images calculées seulement, jamais sur de vraies photos.
- Processeur seulement : ni DirectML, ni carte graphique.
- La limite d'erreur de `compare.py` (5e-4) a été fixée après la première mesure.
- L'empreinte dépend des versions de `requirements.txt`. Avec d'autres versions, relancer `compare.py`.
