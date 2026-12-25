# Outils et versions verrouillés

Relevé du 24-12-2026 sur la machine de référence. Toute mise à jour passe par un nouveau relevé et les tests.

| Outil | Version | Rôle |
|---|---|---|
| Rust (MSVC x64) | 1.100.0 | cœur, moteur image, moteur IA |
| Visual Studio Build Tools | 2022, 17.14 | compilation C/C++ |
| Windows SDK | 26100 | interfaces Windows, signature |
| Node.js, pnpm | 24.18.0, 10.34.7 | interface |
| Tauri, outil Tauri | 2.13.1, 2.13.1 | fenêtre et installateur |
| WebView2, pilote Edge | 159.0.4402.78 | affichage, tests automatiques ; les deux versions doivent rester égales |
| PowerShell | 7.7.1 | scripts |
| Git | 2.55.0 | suivi du code |
| Python | 3.12.10 | développement seulement, jamais livré |
| cargo-deny | 0.22.3 | licences, origines et alertes des bibliothèques Rust |

Les versions exactes des bibliothèques sont dans `Cargo.lock`, `pnpm-lock.yaml` et `tools/python/requirements.txt`.

## Bibliothèques éprouvées en P0
| Bibliothèque | Version | Usage |
|---|---|---|
| Microsoft.Windows.AI.MachineLearning | 2.6.93 (ONNX Runtime 1.30.1) | inférence |
| ort | 2.0.0-rc.15 | accès Rust à ONNX Runtime ; version candidate, à épingler |
| LibRaw | 0.22.2 | RAW |
| lcms2 | 6.3.0 | profils ICC |
| tiff, png, image | 0.11.3, 0.18.1, 0.25.10 | formats |
| webview2-com, windows | 0.39.1, 0.62.2 | mémoire partagée, isolation |
| schemars, jsonschema | 1.2.3, 0.67.0 | contrats ; sans accès réseau |
| TypeScript, json-schema-to-typescript | 7.1.2, 16.0.0 | types de l'interface ; développement |

## Bibliothèques de la version 0.1
| Bibliothèque | Version | Usage |
|---|---|---|
| rusqlite | 0.44.0 | catalogue SQLite |
| zune-jpeg, png | 0.5.19, 0.18.1 | lecture des photos |
| lcms2 | 6.3.0 | profils de couleur |
| React, Vite, Biome | 19.3.1, 8.4.4, 2.6.11 | interface ; les deux derniers en développement seulement |

## Bibliothèques ajoutées en 0.3
| Bibliothèque | Version | Usage |
|---|---|---|
| LibRaw, libjpeg-turbo, zlib | 0.22.2, 3.2.2, 1.3.2 | lecture des RAW ; compilées par `scripts/libraw.ps1` en une seule DLL, avec CMake et Ninja de Visual Studio |
| tiff, flate2 | 0.11.3, 1.1.11 | lecture et écriture des TIFF |
| image-webp | 0.2.5 | lecture et écriture des WebP, sans perte à l'écriture |

## Ajoutés en 0.4
| Bibliothèque ou fichier | Version | Usage |
|---|---|---|
| ONNX Runtime (paquet DirectML) | 1.24.4 | recherche des personnes, sur le processeur ; `scripts/modeles.ps1` vérifie chaque empreinte |
| ort | 2.0.0-rc.15 | accès Rust à ONNX Runtime |
| BlazeFace grand champ, YOLOX-S, MediaPipe multiclasse | empreintes dans `tools/models/files.json` | visages, personnes, cheveux et peau |
| Outils de conversion des modèles | `tools/models/requirements.txt` | développement seulement, jamais livrés |

## Python de développement
Contrôles et images de test : `tools/python/requirements.txt`, avec empreintes (numpy 2.5.5, opencv-python-headless 5.1.0.95, pillow 13.0.0, tifffile 2026.12.12, imagecodecs 2026.11.11, ruff 0.17.8). Pour refaire les essais P0 : onnx 1.24.0, onnxruntime-directml 1.24.4, rawpy 0.28.0.
