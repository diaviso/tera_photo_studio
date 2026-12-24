# ADR-01 — Moteur image en Rust, Python hors produit
**Statut :** DÉCIDÉE · prouvée le 24-12-2026 sur la machine de référence

## Contexte
Le kit v1.0 plaçait tous les traitements dans un worker Python (NumPy, OpenCV, libvips, Pillow, OpenColorIO). Le budget d'interface est un aperçu en moins de 150 ms par mouvement de curseur (doc 13).

Mesure du 24-12-2026 sur la machine de référence (Core Ultra 9 275HX), chaîne simplifiée : exposition, balance des blancs, courbe, saturation, HSL, netteté, conversion 8 bits.

| Aperçu | NumPy 2.2 + OpenCV 4.10 | Rust, 1 fil | Rust, 8 fils |
|---|---|---|---|
| 1600×1067 | 293 ms | 214 ms | 29 ms |
| 2560×1600 | 664 ms | 498 ms | 65 ms |
| 24 MP | 3936 ms | 1838 ms | 341 ms |

Limites de la mesure : image synthétique, code non optimisé des deux côtés, transport vers la fenêtre non compté. L'écart vient surtout du multifil.

## Options
1. Worker Python conservé, code optimisé (Numba, cartes de correspondance).
2. Traitements dans la page web (WebGL) : deux implémentations à garder identiques.
3. **Moteur classique en Rust, dans un processus séparé.**

## Décision
Option 3.
- `image_core` (Rust) est la seule implémentation normative des traitements classiques. Elle tourne dans `tp-image-worker.exe`, distinct de l'interface.
- L'inférence IA tourne dans un second processus Rust, `tp-infer-worker.exe`, qui charge ONNX Runtime (ADR-05).
- Python sert uniquement au développement : conversion des modèles et calculs de référence pour les tests. Il n'est jamais livré.
- Retirés du produit : OpenCV, Pillow, OpenColorIO, PyInstaller. libvips n'est réintroduit que si P0 montre que le traitement par bandes en Rust ne tient pas les grandes images.
- Tauri 2, React et TypeScript restent inchangés.

## Conséquences
- Plus : installateur plus petit, démarrage plus rapide, moins de licences et de DLL, isolation plus simple.
- Moins : débruitage, défloutage, correction locale et LUT sont à écrire en Rust. Chaque opération est comparée à une référence Python en test.

## Résultat de E2 (24-12-2026)
Application Tauri réelle, installée, moteur image dans un processus séparé. Cinq réglages, dont la netteté, à 1600×1067. 110 mouvements de curseur par mesure, du geste à l'image suivante de la fenêtre.

| Transport de l'image vers la fenêtre | Médiane | p95 |
|---|---|---|
| Messages Tauri (6,8 Mo par image) | 128 à 129 ms | 143 à 155 ms |
| **Mémoire partagée WebView2** | 24 à 26 ms | **28 à 30 ms** |

**Décision complémentaire :** les pixels de l'aperçu passent par la mémoire partagée de WebView2 (`CreateSharedBuffer`), en lecture seule côté page. Les messages ne portent que l'en-tête. Si la mémoire partagée est indisponible, l'aperçu est réduit pendant le geste.

Limite : réglages simplifiés, machine rapide. À refaire sur un PC modeste avant P9. Aller-retour 16 bits et RAW : ADR-02 et ADR-03. Installation : ADR-08.

## Retour arrière
Le protocole des workers (doc 11) ne dépend pas du langage : un worker Python peut remplacer le worker Rust sans toucher à l'interface ni au catalogue.
