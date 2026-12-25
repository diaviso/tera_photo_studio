# 06 — Moteurs locaux / Model Hub

## Principe
Modèles gratuits, installés dans l'application et exécutés sur l'ordinateur : déjà inclus, installés en un clic depuis le catalogue, ou importés depuis un fichier. Règles et étiquettes de licence : [ADR-11](../ADR/ADR-11-droits-modeles.md).

## Architecture de moteurs
Un engine adapter implémente capabilities(), probe(), validate(input,params,mode), run(request,progress,cancel), self_test(fixture) et dispose(). Chaque fonction est réelle ou non supportée explicitement. Interfaces dans doc 11. Les modèles/poids sont épinglés ; téléchargement à la demande depuis catalogue approuvé et signée ; pas de pip/git/npm live en production. Un runtime est un pack testé, avec exécutable, DLL et dépendances verrouillés. En 1.0 : ONNX Runtime processeur et Windows ML seulement ([ADR-05](../ADR/ADR-05-gpu.md)). Tout modèle doit exister au format ONNX ou y être converti hors de l'application.

## Registre de candidats (pas autorisation automatique)
Relevé du 24-12-2026. La colonne « Classe » renvoie au [doc 19](19_MATRICE_OPERATIONS.md) ; stratégie de droits dans l'[ADR-11](../ADR/ADR-11-droits-modeles.md).

| Engine/modèle | Usage | Politique | Statut initial |
|---|---|---|---|
| Classic Core | resample, color, masks, denoise, sharpen, export | strict baseline approuvée, options bornées | obligatoire, aucun poids |
| Modèle maison « fidélité » | SR ×2/×4 compact | classe C, hors régions protégées | solution de secours de l'ADR-11 : entraîné sur images aux droits maîtrisés |
| PULSE ×2 et ×4 (Philip Hofmann) | SR photo compact | classe D, hors régions protégées | retenu pour la 0.5 ([ADR-19](../ADR/ADR-19-agrandissement-0.5.md)) ; MIT ; entraînement publié en partie seulement, d'où la classe D |
| Real-ESRGAN | SR photo, compression | classe D, hors régions protégées | candidat non approuvé ; code BSD-3 ; droits des poids sans réponse publique, données d'entraînement DIV2K réservées à la recherche |
| Real-ESRGAN NCNN Vulkan | SR GPU portable | — | hors 1.0 (ADR-05) |
| SwinIR | SR/denoise/deblock selon checkpoint | classe C ou D selon checkpoint, zones non protégées | candidat ; code Apache-2.0 vérifié, poids à instruire |
| HAT | super résolution | classe C ou D selon checkpoint, hors régions protégées | candidat lourd ; code Apache-2.0 vérifié, poids à instruire |
| PULSE | agrandissement ×2 et ×4 | classe D (entraînement décrit en partie), hors régions protégées | au catalogue ([ADR-18](../ADR/ADR-18-modeles-0.5.md)) ; MIT ; qualité à mesurer |
| NAFNet-SIDD largeur 32 | débruitage | classe C, hors régions protégées | au catalogue ; MIT et Apache-2.0 ; conversion ONNX d'un tiers, à comparer |
| NAFNet-REDS largeur 64 | flou de bougé | classe C, hors régions protégées | candidat ; conversion ONNX trop peu décrite |
| GFPGAN | restauration visage générative | Restauration explicite uniquement | candidat, licence code Apache-2 avec exceptions ; poids à valider |
| CodeFormer | restauration visage | Restauration explicite uniquement | bloqué : licence S-Lab non commerciale, sauf autorisation écrite |
| SUPIR | restauration générative lourde | — | hors 1.0 (exige PyTorch, matériel lourd) |
| SAM 2 | segmentation assistée | peut proposer masques ; pas preuve visage | candidat ; code/checkpoints Apache-2 selon README, vérifier version/tiers |
| YuNet (OpenCV Zoo) | détection de visages, régions non identifiantes | garde Strict | premier candidat ; fichiers publiés sous MIT, données d'entraînement à examiner ; repli classique complet intégré |
| YOLOX (OpenCV Zoo) | détection de personnes, second avis pour l'état de couverture (ADR-12) | garde Strict | retenu en E7 ; Apache-2.0 déclarée ; sans lui, `NONE_FOUND` devient `UNCERTAIN` |
| Segmentation tête et cheveux | masque protecteur : cheveux, tresses, barbe, coiffe, cou | garde Strict | MediaPipe multiclasse retenu pour les essais ; fiche officielle à lire avant livraison ; sans lui, marge large autour de la tête entière |
| LaMa / équivalent autorisé | inpainting zones non protégées | interdit documentaire, revue | candidat selon licence poids et droit dépendances |
| Correction optique | profil appareil/lentille, classique | global autorisé profil vérifié | pack de profils calibrés/licenciés, manuel fallback |

Pour la version 1.0, au moins un moteur SR neuronal et une segmentation/détection locale approuvés et testés (sinon gate BLOCKED), en plus noyau classique. L'absence de modèle ne bloque pas les versions internes 0.1 à 0.4. Denoise/deblur classiques utilisables offline sans téléchargement. Restauration visage générative optionnelle à modèle autorisé, jamais indispensable pour Strict. Si modèle candidat non acceptable, choisir alternative licite équivalente, consigner ADR et test ; ne jamais livrer checkpoint non autorisé. Aucun modèle imposé si hardware insuffisant.

## Manifest obligatoire
```json
{
  "schemaVersion": 1,
  "modelId": "vendor.model",
  "release": "pinned-version",
  "kind": "super_resolution",
  "artifact": {"sourceUrl":"<official HTTPS>","sizeBytes":0,"sha256":"<64 hex>","format":"onnx"},
  "licenses":{"code":"<SPDX or custom>","weights":"<verified terms>","redistribution":"unknown","commercialUse":"unknown","source":"<official URL>"},
  "compatibility":{"os":["windows-x64"],"runtimePack":"winml@2.6.93","providers":["cpu"],"minVramMb":null,"minRamMb":null},
  "capabilities":{"scales":[2,4],"channels":[3],"inputColor":"srgb","inputRange":"0..1","maxTile":512,"tileMultiple":16,"overlap":32,"operationClass":"D","identityModes":["outside_protected_only"]},
  "selfTest":{"fixtureId":"sr-pattern-v1","toleranceProfile":"<qualified>"},
  "origin":{"publisher":"<verified>","revision":"<commit>","signature":"<detached signature reference>"}
}
```
Exemple de forme et valeurs illustratives (un test vérifie qu'il est refusé tel quel), **ne pas publier** de manifeste contenant placeholders/0/inconnues sur champs bloquants. Catalog schema refuse inconnue de redistribution pour distribution intégrée, hash invalide, poids non sûr, URLs domaine hors allowlist ou licence absente. Les capabilities viennent de qualification, pas des descriptions marketing. `operationClass` vaut C ou D, et D en cas de doute ; elle est `null` pour un modèle d'analyse (détection, segmentation), dont `identityModes` vaut `analysis_only`. Source URL et empreinte vérifiées indépendamment ; le catalogue est contrôlé et signé par l'éditeur du logiciel (nom juridique à confirmer par le titulaire).

## Installation
États NOT_INSTALLED → QUEUED → DOWNLOADING → VERIFYING → STAGED → SELF_TESTING → READY ; PAUSED (coupure ou pause, ce qui est reçu est gardé) ; FAILED/QUARANTINED/INCOMPATIBLE/BLOCKED. Réalisé en 0.5 pour un modèle d'un seul fichier, au processeur ([ADR-18](../ADR/ADR-18-modeles-0.5.md)) ; ZIP, données externes et packs de moteur ne sont pas acceptés. Avant : taille + espace x2 staging, licence lisible, hardware check, consentement. Téléchargement HTTPS avec timeout/reprise uniquement ETag compatible, max bytes, hash SHA-256 vérifié ; ZIP traversal/reparse check, aucune extraction exécutable hors pack signé. Staging sur volume cible, atomic rename et transaction registry. Self-test offline miniature, forme, dtype, finite values, déterminisme dans limites, latence/VRAM. Échec : rollback, retirer staging et conserver précédente version. Suppression après leases refcount zéro ; pin version par job/recipe. Offine import pack vérifié par signature/hash du catalogue. Jamais chargement .pth pickle arbitraire ; conversion de modèle de provenance vérifiée en pipeline build isolé, pas dans app utilisateur. ONNX external_data contrôlé ; tous fragments hashés, chemins relatifs sûrs. Safetensors ne dispense pas validation parsing/licence.

## UX
Catalogue searchable, filtres CPU/GPU, VRAM, tâche, licence, qualité mesurée, offline. Montrer taille réseau et disque distinctes, throughput observé par modèle/runtime, dernier self-test, mode identité compatible, raison indisponible. Slow laptop : proposer preset classique et résolution raisonnable, pas fausse accélération. Deux boutons : « Installer » (catalogue) et « Importer un fichier » (ONNX). Étiquette de licence toujours visible. L'utilisateur peut épingler un modèle, comparer outputs, supprimer pack non utilisé, exporter liste versions et réinstaller. Sources catalogue uniquement après consentement réseau.

## Bench et sélection
Corpus local consenti et synthétique ; comparer à baseline sur dégradations simulées (downsample connu/noise/compression) et vrais cas sans référence revus. Pour modèle SR tester scale exact, halos, texte, textures, ciel, portraits masqués, silhouette, grain, tuiles à 256/512/1024, CPU/GPU. Choisir par image selon type, disponibilité, politique, mémoire, coût et seuils mesurés ; si confidence faible, ne pas auto choisir le plus génératif. Garder les résultats de benchmark structurés (hardware ID local sans serial, driver, model, size, time, memory, sample count), versionnés ; pas de promesses universelles.
