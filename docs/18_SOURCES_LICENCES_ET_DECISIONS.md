# 18 — Sources techniques, licences et décisions

## Méthodologie
Références primaires consultées le 23 décembre 2026 pour décisions principales ; compléments du 24 décembre 2026 dans le second tableau. Les décisions qui en découlent sont dans [ADR/](../ADR/README.md). Liens susceptibles d'évoluer. Modèles et fournisseurs candidats techniques, pas audit juridique ni validation exécutée. Licences dépôt/poids/datasets/DLL/codecs/assets distinctes ; confirmer version et SHA en P0 et à chaque update. Licence manquante bloque redistribution. Repères marché sans copie d'interface/asset.

| Source primaire / auteur ou organisation / consultation 23-12-2026 | Utilisation |
|---|---|
| Tauri — [Embedding External Binaries](https://v2.tauri.app/develop/sidecar/) | sidecars, permissions ; Rust core + worker autonome |
| ONNX Runtime/Microsoft — [DirectML](https://onnxruntime.ai/docs/execution-providers/DirectML-ExecutionProvider.html) | DirectML toujours supporté, évolution WinML ; étage immédiat de l'ADR-05 |
| Microsoft Learn — [Windows ML execution providers](https://learn.microsoft.com/windows/ai/new-windows-ml/supported-execution-providers) | EP CPU/GPU/NPU selon matériel, catalogue dynamique Windows 11 24H2+ |
| Microsoft Learn — [Install Windows ML providers](https://learn.microsoft.com/en-us/windows/ai/new-windows-ml/initialize-execution-providers) | installation/enregistrement/sélection distincts |
| ONNX Runtime — [CUDA EP](https://onnxruntime.ai/docs/execution-providers/CUDA-ExecutionProvider.html) | matrice CUDA/cuDNN versionnée |
| LibRaw team — [documentation](https://www.libraw.org/docs/) | RAW et double régime licence ; qualifier mode |
| libvips team — [libvips](https://www.libvips.org/) | en réserve (ADR-01) ; demand-driven, faible mémoire, LGPL-2.1-or-later |
| Xintao Wang et al. — [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN), [licence code](https://github.com/xinntao/Real-ESRGAN/blob/master/LICENSE) | BSD-3-Clause dépôt ; droits poids non présumés |
| Real-ESRGAN — [discussion poids #1018](https://github.com/xinntao/Real-ESRGAN/issues/1018) | question tierce ouverte illustrant l'incertitude ; pas autorisation |
| Xintao Wang et al. — [Real-ESRGAN-ncnn-vulkan](https://github.com/xinntao/Real-ESRGAN-ncnn-vulkan) | hors 1.0 (ADR-05) |
| Jingyun Liang et al. — [SwinIR](https://github.com/JingyunLiang/SwinIR) | SR/denoise/deblock, projet Apache-2, dépendances |
| XPixelGroup — [HAT license](https://github.com/XPixelGroup/HAT/blob/main/LICENSE) | candidat SR, confirmer version/poids |
| Megvii Research — [NAFNet](https://github.com/megvii-research/NAFNet) | restauration, licence et checkpoints à vérifier |
| Tencent ARC — [GFPGAN license](https://github.com/TencentARC/GFPGAN/blob/master/LICENSE) | code Apache-2 sauf tiers ; restauration reconstructive jamais Strict |
| Shangchen Zhou et al. — [CodeFormer](https://github.com/sczhou/CodeFormer) | NTU S-Lab License 1.0 ; commercial bloqué jusqu'à autorisation |
| Meta AI — [SAM 2](https://github.com/facebookresearch/sam2) | code/checkpoints Apache-2 selon README, exceptions assets, segmentation |
| Adobe — [Firefly Upscale](https://developer.adobe.com/firefly-services/docs/firefly-api/guides/how-tos/upscale/) | async, guide consulté max sortie 6K ; confirmer par version |
| Replicate — [Create prediction](https://replicate.com/docs/topics/predictions/create-a-prediction) | sync/async et polling, privilégier polling desktop |
| Replicate — [Webhooks](https://replicate.com/docs/topics/webhooks) | rétention décrite, vérifier par compte/modèle |
| MCP — [Specification 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28/), [versions](https://modelcontextprotocol.io/specification/versioning) | version actuelle, épinglée ; contrôle utilisateur et outils risqués |
| MCP — [Security Best Practices](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/security_best_practices) | restrictions stdio, OAuth, proxy/injection |
| OWASP — [MCP Security](https://cheatsheetseries.owasp.org/cheatsheets/MCP_Security_Cheat_Sheet.html) | moindre privilège, credentials isolés/validation |
| Adobe — [Lightroom Classic Enhance](https://helpx.adobe.com/fr/lightroom-classic/desktop/process-and-develop-photos/enhance-details.html) | repère marché denoise, détails RAW et SR linéaire ×2 |
| Topaz Labs — [Recover Faces](https://docs.topazlabs.com/photo-ai/user-guides/recover-faces-in-an-image) | repère marché récupération visage et réglage intensité ; TeraPhoto différencie politique stricte |

### Compléments vérifiés le 24-12-2026
| Source | Constat utilisé |
|---|---|
| [DIV2K](https://data.vision.ee.ethz.ch/cvl/DIV2K/) | images réservées à la recherche académique ; concerne les modèles entraînés dessus |
| [Real-ESRGAN, entraînement](https://github.com/xinntao/Real-ESRGAN/blob/master/docs/Training.md) | jeux DF2K (dont DIV2K) et OST ; page à relire en E7 |
| [YuNet, OpenCV Zoo](https://github.com/opencv/opencv_zoo/tree/main/models/face_detection_yunet) | fichiers du dossier sous licence MIT |
| [NAFNet, licence](https://github.com/megvii-research/NAFNet/blob/main/LICENSE), [SwinIR, licence](https://github.com/JingyunLiang/SwinIR/blob/main/LICENSE) | MIT et Apache-2.0 pour le code |
| [MediaPipe, segmentation](https://ai.google.dev/edge/mediapipe/solutions/vision/image_segmenter) | modèles cheveux et multiclasse existants ; licence des poids **non vérifiée** |
| [Windows ML, paquet NuGet 2.6.93](https://www.nuget.org/packages/Microsoft.Windows.AI.MachineLearning) | contient ONNX Runtime 1.30.1 et DirectML ; redistribution permise sous les conditions de Microsoft, qui prévoient une collecte de données et des obligations envers l'utilisateur final |
| [LibRaw 0.22.2](https://github.com/LibRaw/LibRaw) | LGPL-2.1 ou CDDL-1.0 au choix ; compilé ici en DLL séparée ; **CDDL-1.0 retenue** en 0.3 ([ADR-16](../ADR/ADR-16-retouche-0.3.md)) |
| [raw.pixls.us](https://raw.pixls.us/) | fichiers RAW réels ; seuls ceux marqués CC0 sont utilisés |
| [libde265 1.1.3](https://github.com/strukturag/libde265) | LGPL-3.0 ou suivante ; compilé ici en DLL séparée, remplaçable ; brevets HEVC : voir l'[ADR-26](../ADR/ADR-26-photos-iphone.md) |
| [OpenCV Zoo](https://github.com/opencv/opencv_zoo) | YOLOX, EfficientSAM, LaMa sous Apache-2.0 ; YuNet, NAFNet sous MIT, par dossier |
| [PD12M](https://huggingface.co/datasets/Spawning/PD12M) | jeu d'images, licence CDLA-Permissive-2.0 déclarée ; piste pour le modèle maison |
| [VoiceStudio](https://github.com/debpalash/VoiceStudio) | référence d'usage : catalogue de modèles locaux dans l'application ; poids par défaut non commerciaux. Code AGPL-3.0 : ne pas le réutiliser |
| [ONNX Runtime, CUDA](https://onnxruntime.ai/docs/execution-providers/CUDA-ExecutionProvider.html) | CUDA 13 par défaut depuis la 1.27 |
| [Microsoft, options de signature](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) | pays admis au service de signature |
| [Tauri, WebDriver](https://v2.tauri.app/develop/tests/webdriver/) | pilote Edge de même version que l'environnement testé |

### Utilisé par la version 0.3, relevé du 25-12-2026
| Source | Usage et licence |
|---|---|
| [libjpeg-turbo 3.2.2](https://github.com/libjpeg-turbo/libjpeg-turbo), [zlib 1.3.2](https://github.com/madler/zlib) | liées avec LibRaw dans la même DLL, sans modification ; licences IJG et BSD-3-Clause, et Zlib. `scripts/libraw.ps1` vérifie l'empreinte de chaque version |
| Bibliothèques Rust `tiff` 0.11.3, `image-webp` 0.2.5, `flate2` 1.1.11 | TIFF, WebP et compression ; MIT, ou MIT et Apache-2.0 au choix |
| Adobe Cube LUT 1.0 | format des tables de couleurs `.cube` |
| Méthodes publiées, programmées dans `crates/image_core` et `crates/raw` | OKLab (Björn Ottosson, domaine public), adaptation de Bradford, températures de Krystek (1985) et McCamy (1992), courbes de Fritsch et Carlson, filtre guidé (He, Sun et Tang), défloutage de Richardson et Lucy |
| Échelle de teintes de peau Monk, publiée par Google | dix couleurs de référence pour mesurer l'effet d'une table ; licence à relire avant toute diffusion |

### Ajouté par la version 0.4, relevé du 25-12-2026
| Source | Usage et licence |
|---|---|
| [ONNX Runtime 1.24.4, paquet DirectML](https://www.nuget.org/packages/Microsoft.ML.OnnxRuntime.DirectML/1.24.4) | fait tourner les modèles sur le processeur ; MIT, textes joints à l'installateur. Aucun envoi de données vu dans cette version ; ne pas prendre la 1.31.0 ou plus sans relire sa collecte |
| [BlazeFace, grand champ](https://huggingface.co/litert-community/MediaPipe-FaceDetector-BlazeFace-Full-Range) | visages ; Apache-2.0. Fichier d'origine converti ici en ONNX par `tools/models/convert.py`, sans changer les poids ; écart mesuré par `compare.py` |
| [MediaPipe, segmentation multiclasse](https://huggingface.co/litert-community/MediaPipe-ImageSegmenter-Selfie-Multiclass) | cheveux et peau ; Apache-2.0. Converti de la même façon |
| [YOLOX, OpenCV Zoo](https://github.com/opencv/opencv_zoo/tree/main/models/object_detection_yolox) | personnes entières ; Apache-2.0 |
| Bibliothèques Visual C++ de Microsoft (`msvcp140`, `msvcp140_1`, `vcruntime140`, `vcruntime140_1`) | exigées par ONNX Runtime et livrées à côté du programme. Les conditions des Build Tools demandent une licence d'un produit Visual Studio. L'édition Community est gratuite et [Microsoft l'ouvre aux développeurs individuels](https://visualstudio.microsoft.com/vs/community/) ; la [page de redistribution](https://learn.microsoft.com/visualstudio/releases/2022/redistribution) permet alors de joindre ces fichiers sans les modifier (relevé du 26-12-2026). [Licence Community 2022](https://visualstudio.microsoft.com/vs2022-ga-community/) relue le 27-12-2026 : un particulier peut créer ses propres applications, pour les vendre ou pour tout autre usage ; il doit y ajouter des fonctions importantes, faire accepter des conditions protectrices et ne pas employer les marques de Microsoft. **Acceptée par le titulaire le 27-12-2026** |

Les images qui ont servi à entraîner ces modèles ne sont pas toutes connues : la licence des poids est claire, l'origine des images reste à examiner avant la 1.0 (ADR-11).

## Documentation à qualifier en P0, puis P8 pour les fournisseurs (pas attestée intégralement ici)
[Tauri](https://v2.tauri.app/), [SQLite](https://sqlite.org/), [Little CMS](https://www.littlecms.com/), [OpenCV](https://docs.opencv.org/) (tests), [fal](https://docs.fal.ai/), [Stability](https://platform.stability.ai/), [Microsoft Credential Management](https://learn.microsoft.com/windows/win32/secauthn/credentials-management). Docs exactes, prix/rétention, droits, endpoints, auth avant intégration. LaMa, détecteur de personnes, segmentation tête/cheveux, codecs et ICC : trouver sources officielles et confirmer licences.

### Ajouté par la version 0.5, relevé du 25-12-2026
| Source | Usage et licence |
|---|---|
| [DirectML 1.15.4](https://www.nuget.org/packages/Microsoft.AI.DirectML/1.15.4) | fait travailler la puce graphique, quelle que soit la version de Windows ; conditions de Microsoft jointes à l'installateur. Leur article 1 a) permet de copier et de distribuer la bibliothèque dans une application pour Windows, pas de la proposer seule. À relire par le titulaire avant une diffusion |
| [PULSE ×2 et ×4](https://huggingface.co/Phips/PULSE), © Philip Hofmann | agrandissement appris ; MIT, version fixée par son empreinte. Classe D : le modèle dont il part n'est pas publié ([ADR-19](../ADR/ADR-19-agrandissement-0.5.md)) |

## Registre obligatoire
artifactId, release/commit, URL officielle, code SPDX, poids terms/hash, dataset notices, commercial yes/no/unknown, redistribute yes/no/unknown, attribution, restrictions, evidence URL/date, reviewer, decision, recheck. Runtime DLL, fonts, icônes, fixtures, LUT/profils inclus. LGPL/libraw : revue liaison/notice. Si seulement usage utilisateur licite sans redistribution : import validé et consentement, pas héberger. Ambiguïté -> BLOCKED commercial.

## Hypothèses
Windows 11 x64 ; machine de référence décrite au doc 15 ; support à mesurer P0, pas 10/ARM annoncé. Architecture Tauri et workers Rust, à valider sur PC réel ; remise gratuite à une seule personne, qui s'en sert dans son travail (ADR-25, 26-12-2026) ; les droits d'usage commercial restent exigés ; pas d'inspection de code tiers privé. Noms de travail TeraPhoto Studio/Tera IdentityLock : disponibilité marque à vérifier. Core sans abonnement, coûts possibles signature/API/licences/hardware/hébergement updates ; inconnus, aucun prix promis. Cette suite est spécification complète de réalisation, pas preuve app ou modèles fonctionnels. Seuils qualité/perf à mesurer empiriquement.
