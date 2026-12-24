# ADR-05 — Un seul moteur d'inférence, accélération par étages
**Statut :** DÉCIDÉE · prouvée le 24-12-2026 sur NVIDIA et Intel ; AMD non testé. Révisée après essai : DirectML revient, CUDA disparaît.

## Contexte
Le kit v1.0 prévoyait six voies : processeur, CUDA, Windows ML, DirectML, PyTorch, NCNN. Chacune demande ses DLL, ses tests et ses licences. ONNX Runtime indique que DirectML est en maintenance et que les nouveautés vont à Windows ML. Windows ML fournit des moteurs pour NVIDIA, Intel et AMD.

## Décision
Un seul moteur est livré : ONNX Runtime, dans la version du paquet Windows ML de Microsoft. Il est utilisé en trois étages.

| Étage | Rôle | Statut 1.0 |
|---|---|---|
| Processeur | Toujours disponible | obligatoire |
| DirectML, déjà contenu dans ce moteur | Accélération immédiate, sans téléchargement | obligatoire |
| Moteurs spécialisés de Windows ML (NVIDIA, Intel, AMD) | Plus rapides ; Windows les télécharge à la demande, 220 à 280 Mo une fois installés | facultatif, proposé avec consentement |
| CUDA séparé, NCNN, PyTorch | — | hors 1.0 |

DirectML n'évolue plus. Si un modèle futur le dépasse, on passe au moteur spécialisé ou au processeur.

## Conséquences
- Moteurs spécialisés réservés à Windows 11 24H2 ou plus récent ; ailleurs, DirectML ou le processeur.
- Le téléchargement d'un moteur spécialisé demande un consentement réseau, puis l'usage est hors connexion.
- Les moteurs ne donnent pas exactement les mêmes pixels : le moteur utilisé est inscrit dans l'historique de chaque image.
- Les conditions de Microsoft prévoient une collecte de données et des obligations envers l'utilisateur final. Collecte à désactiver si possible, sinon à annoncer ; à régler avant toute diffusion.
- Les modèles qui exigent PyTorch (SUPIR) sortent du périmètre. Un modèle doit exister au format ONNX ou s'y convertir.
- AMD n'est annoncé qu'après un test sur une vraie machine AMD.

## Résultat de E4 (24-12-2026)
Programme Rust non empaqueté, Real-ESRGAN compact ×4, image de 256×256.

| Puce et moteur | Temps par image | Écart maximal avec le processeur |
|---|---|---|
| Processeur Core Ultra 9 | 190 à 377 ms selon la charge | référence |
| Intel intégré, DirectML | 161 à 162 ms | nul |
| Intel intégré, OpenVINO | 63 à 64 ms | 1,9 sur 255 |
| NVIDIA RTX 5060, DirectML | 21 à 22 ms | nul |
| NVIDIA RTX 5060, TensorRT RTX | 17 à 18 ms | 1,6 sur 255 |

- Tous ces moteurs fonctionnent aussi dans le processus isolé, réseau refusé (ADR-04). L'ordinateur entier n'a pas été déconnecté.
- La puce NPU refuse ce modèle, dont les dimensions sont variables : hors 1.0.

## Retour arrière
ONNX Runtime standard (licence MIT), sur processeur, si les conditions de Microsoft posent problème.
