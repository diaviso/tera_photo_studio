# 01 — Architecture logiciel et stack

## Choix normatifs et raison
Windows 11 x64 cible principale ; Windows 10 et ARM64 non annoncés avant essais dédiés. Application desktop Tauri 2, WebView2, Rust stable, TypeScript strict, React, Vite, pnpm, stores typés minimaux et grille fenêtrée écrits pour le projet, CSS variables + composants accessibles originaux. Canvas/WebGL2 pour preview accélérée seulement après test, fallback Canvas2D. Pas de serveur Node embarqué en production.

Rust : orchestration, SQLite (rusqlite), validation, file durable, secrets DPAPI/Credential Manager, système de fichiers, politique, réseau HTTP TLS, updater. Deux workers Rust isolés ([ADR-01](../ADR/ADR-01-stack.md)) : `tp-image-worker` (décodage, traitements classiques, masques, composition, encodage) et `tp-infer-worker` (inférence IA). Python sert au développement seulement (conversion de modèles, calculs de référence des tests) et n'est jamais livré. Inférence : un seul moteur livré, l'ONNX Runtime de Windows ML ; processeur toujours disponible, DirectML pour l'accélération immédiate, moteurs spécialisés facultatifs sur Windows 11 24H2+ ; CUDA séparé, NCNN et PyTorch hors 1.0 ([ADR-05](../ADR/ADR-05-gpu.md)). Pixels d'aperçu transmis à la fenêtre par la mémoire partagée de WebView2. Une seule implémentation normative des traitements et de la composition, dans `image_core` ; la UI ne modifie pas les pixels d'export. Le cœur vérifie manifestes, inputs, résultats et applique la politique finale. Pour IdentityLock, le worker image compose et `export_guard`, dans le cœur, contrôle ([ADR-06](../ADR/ADR-06-composition.md)) : celui qui compose ne valide pas son propre travail.

LibRaw (DLL séparée, chargée seulement par `tp-image-worker`) pour décodage RAW ; Little CMS 2 pour ICC ; libde265 (DLL séparée, même règle) pour les tuiles des HEIC, leur structure, leur assemblage et leurs couleurs étant faits par `crates/heif` ; LUT .cube et traitement par bandes écrits dans `image_core`. libvips seulement si P0 montre que le traitement par bandes ne suffit pas. NumPy et OpenCV : références de test uniquement. Choisir codecs TIFF/PNG 16 bits réellement compatibles par roundtrip avant publication ([ADR-03](../ADR/ADR-03-formats.md)).

Versions exactes : P0 produit `toolchain.lock.md`, fichiers lock réels et rapport support Windows. Ne pas déclarer un runtime « dernière version » non vérifié. Éviter charge GPU inutile, pas d'obligation CUDA sur PC AMD/Intel. Sources et limites dans doc 18.

## Topologie
```mermaid
flowchart LR
 UI[WebView React] -->|IPC commandes typées| CORE[Rust Core]
 CORE --> CATALOG[(SQLite + journal)]
 CORE --> SEC[Policy + consentement + secrets]
 CORE --> JOB[Scheduler durable]
 JOB -->|stdio JSON-RPC| WORK[tp-image-worker : traitements et composition]
 WORK -->|artefacts workspace| TMP[Cache / staging]
 WORK --> CL[Codec / opérations classiques]
 CORE -->|requête limitée| MODEL[tp-infer-worker : inférence ONNX]
 MODEL --> TMP
 CORE -->|consentement + TLS| CLOUD[API externe]
 CORE -->|approbation| EXT[Broker extensions / MCP]
 CORE --> EXPORT[export_guard : contrôle par rendu, publication atomique]
 EXPORT --> DEST[Destination utilisateur]
 ORIG[Originaux lecture seule] --> CORE
 CORE -->|copie de lecture autorisée| WORK
```
Le worker IA n'a pas accès au catalogue ni aux originaux ; reçoit des artefacts ciblés. Le worker de confiance détient les masques et compose. Pas de partage global de chemin par la UI ; handles opaques. Le système de fichiers et les permissions du process doivent concrètement mettre ces frontières en œuvre ; si isolation non démontrée, ne pas exécuter d'extension non approuvée ([ADR-04](../ADR/ADR-04-permissions.md)).

## Arborescence
Cible de départ. Au 25-12-2026, le dépôt est plus simple : `crates/core` réunit catalogue, travaux et politique, avec `image_core`, `export_guard`, `platform`, `protocol` et `raw` ; `apps/desktop/src` est rangé par écrans (`screens`), panneaux (`panels`), bibliothèque (`library`) et retouche (`retouch`) ; les essais sont dans chaque crate et dans `tools/python/ui`.
```
TeraPhotoStudio/
 AGENTS.md README.md IMPLEMENTATION_STATUS.md
 docs/ ADR/ licenses/ fixtures/
 apps/desktop/
   package.json vite.config.ts tsconfig.json
   src/
     app/ router/ pages/ features/ components/ design/
     previews/ state/ ipc/ i18n/ hooks/ utils/ tests/
   src-tauri/
     Cargo.toml tauri.conf.json capabilities/
     src/ main.rs commands/ authz/ state/ shutdown/
     icons/ binaries/
 crates/
   domain/ catalog/ scheduler/ policy/ model_registry/ providers/
   asset_store/ diagnostics/ export_guard/ protocol/ image_core/
 workers/
   image_worker/ infer_worker/
   runtimes/ cpu/ winml/
 tools/python/ (développement : images de test, contrôles, conversion de modèles, références)
 contracts/ schemas/ generated/ samples/
 resources/ presets/ profiles/ translations/ model_catalog/
 scripts/ setup.ps1 build.ps1 check.ps1 package.ps1 benchmark.ps1
 tests/ contract/ integration/ e2e/ golden/ security/ installer/
 .github/workflows/
```
Rust crates dépendent du domain et des ports, jamais de la UI ; protocol versionné. Types Rust de `protocol` comme source unique, JSON Schema puis DTO TypeScript générés, tests de conformité croisés ([ADR-13](../ADR/ADR-13-contrats.md)). Tous les événements ont correlation ID. Tauri commandes fines, pas de commande shell générique. Pas de dossier serveur, pas de login obligatoire.

## Frontières
| Module | Données possédées | Ne peut pas faire |
|---|---|---|
| Catalog | tables, transactions, index | charger un modèle, appeler cloud |
| Asset store | handle -> chemin canonique, hash, leases | exécuter plugin |
| Policy | mode identité, consentements, restrictions, limites | modifier original |
| Scheduler | état durable, plans figés, retry | publier sans guard |
| Registry | manifests, licences, artefacts signés | auto-exécuter script |
| Image core | decode, rendu, masques, composition | demander paiement/clé, valider sa propre composition |
| IA | inférence bornée | accès arbitraire disque/réseau |
| Providers | estimation, upload autorisé, récupération | contourner politique |
| Export guard | contrôle de chaque rendu, destination, rapport | écraser source, décoder un format tiers |
| UI | présentation, drafts, intent utilisateur | décision sécurité |

## Flux transactionnel principal
Importer : dialogue natif -> handles -> hash & probe -> asset + preview -> transaction. Éditer : brouillon local -> commande recipe.validate -> snapshot version -> aperçu avec generation ID. Lancer : compiler workflow + autoriser + réserver espace -> créer jobs -> worker -> candidat -> contrôle -> review si nécessaire -> export plan -> publish atomique -> résultat et journal. Au redémarrage récupérer lease expiré ; jamais refaire un upload payant sans déterminer état serveur.

## Réalité matérielle et isolation
Workers démarrés via executable signé/allowlist + args fixes ; stdio, sans port réseau ouvert dans le mode local. Parent process job object Windows, kill tree, cgroups non pertinents sur Windows. Pour packs non fiables : sandbox AppContainer/équivalent vérifié, restrictions filesystem/network, tests de fuite ; sinon refus d'exécution arbitraire. Job Object seul ne constitue pas une sandbox. En mode simple, pack intégré fiable et aucune extension de code activée par défaut.

## ADR obligatoires
Les ADR-01 à 16 sont rédigées dans [ADR/](../ADR/README.md). Celles marquées « À PROUVER » attendent une preuve sur machine réelle. Chaque nouvelle ADR : contexte, options, décision, conséquences, preuve, stratégie rollback.
