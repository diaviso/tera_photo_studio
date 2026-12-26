# 08 — Catalogue, persistance et fichiers

## Chemins Windows
Installer en per-user, AppData Local via APIs système : TeraPhotoStudio/{catalog,cache,models,runtimes,logs,staging,backups}. Catalogue par défaut catalogue.sqlite ; projets peuvent être relocatables via wizard. Ne pas supposer C: ni écrire dans Program Files. Config UI non secrète dans SQLite ou config versionnée. Secrets en Windows Credential Manager/DPAPI, références opaques en DB. Sources restent là où elles se trouvent, accessibles par path canonique validé ; import option copie en dossier projet explicitement choisi. Ne pas toucher autres photos. Export cible distincte. Chiffrement disque recommandé si photos sensibles ; ne pas prétendre DB chiffrée si non implémentée.

## SQLite
Foreign keys ON à chaque connexion, WAL + busy_timeout, writer sérialisé/core, migrations versionnées transactives, indexes adaptés, checks. Dates UTC ISO ou epoch millis cohérent ; local pour affichage. IDs UUID, JSON canonique validé schema. SHA256 content hash, path case-insensitive Windows pour comparaisons de destination ; ne pas utiliser chemin seul comme identité. Pas de DB écriture par worker.

La version 0.6 utilise le **schéma 6**. Les fichiers `schema_1.sql` à `schema_6.sql` de [crates/core/src](../crates/core/src/schema_6.sql) font foi. Tables en place : migrations, assets, asset_locations, folders, revisions, plans, batches, jobs, artifacts, exports, guards, projects, project_assets, collections, collection_assets, tags, asset_tags, diagnostics, dismissed, settings, coverage, profiles, people, reviews, models, install_tasks, catalog_seen, presets, preset_favorites, cohort_members, workflows, workflow_versions. Les autres sont prévues et seront créées dans leur phase.

| Table | Champs principaux et contraintes |
|---|---|
| projects | id PK, name, note, version, created_at, updated_at, archived_at |
| assets | id PK, content_sha256, size_bytes, media_type, width,height,orientation,icc_hash, exif_json borné, imported_at ; index hash ; étoiles 0..5, choix, note, appareil, date de prise de vue, état de l'original, retirée le ([ADR-15](../ADR/ADR-15-phototheque-0.2.md)) ; révision courante, retouchée ou non, version de la vignette, lumière notée par l'appareil pour un RAW |
| folders | id PK, parent, path, name : arborescence des originaux |
| asset_locations | id PK, asset_id FK, folder FK, canonical_path, volume/file_identity si disponible, mtime, status, last_verified ; unique(path) selon stratégie Windows |
| project_assets | project_id FK, asset_id FK, added_at ; PK composite |
| collections | id, project_id nullable, name, kind manual/smart, query_json nullable, version, removed_at |
| collection_assets | collection_id,asset_id ; PK composite |
| tags/asset_tags | tag id, name unique dans le catalogue ; mapping composite |
| diagnostics | asset_id PK, version des mesures, netteté, lumière, zones bouchées et brûlées, empreinte visuelle, couleurs, signalements, created_at |
| dismissed | groupes de photos que l'utilisateur a dit ne pas être des doublons |
| coverage | ce que l'**utilisateur** a dit : asset_id PK, state, nobody (il n'y a personne), confirmed_at, mask_sha256 nullable (zones retenues), added (têtes montrées à la main, en fractions de la photo) ; sans ligne, l'état vient de `people` |
| people | ce que l'**application** a trouvé : asset_id PK, state RELIABLE/NONE_FOUND/UNCERTAIN, reasons, detector (version de la recherche et empreintes des modèles), mask_sha256 nullable, found_at. Ni visage découpé, ni points du visage, ni empreinte faciale |
| cohorts | id, project_id, reference_asset_id nullable, method_version, created_at |
| cohort_assets | cohort_id, asset_id, distance ; PK composite |
| masks | pas de table : chaque masque de personnes est un fichier `catalog/masks/<empreinte>.mask`, nommé par son contenu et effacé dès que plus rien ne le cite. Les zones retouchées à la main sont dans la recette |
| revisions | id, asset_id, parent_id nullable, recipe_json (réglages, cadre et zones ; 256 Kio au plus), recipe_hash, policy_mode, kind (edit/mode/variant), created_at, name nullable (donné par l'utilisateur) ; hors ce nom, une ligne ne change plus une fois écrite |
| variants | seq PK, id unique, asset_id FK, name nullable (la première retouche), revision_id (où elle en était), open (une seule par photo), created_at, removed_at ; aucune ligne tant que la photo n'a qu'une retouche. La variante ouverte est la recette courante de `assets` |
| artifacts | id, asset_id, revision_id, kind (baseline/candidate/master/rendition/preview), parent_artifact_id nullable, rendition_spec_json nullable, relative_path, sha256, width,height,format,icc_hash, size_bytes, status, last_used ; pour la provenance : engine (nom, version, empreinte) et people_json (recette suivie sur les personnes), vides avant la 0.4 |
| models | id, release (PK composite), source (catalog/import), sha256, size_bytes, body (nom, droits, crédits, capacités, gardés tels que montrés à l'installation), state (ready/quarantined), reason, active, installed_at, tested_at ; une seule version active par id. Le fichier est `models/<id>/<release>/model.onnx` |
| catalog_seen | kind PK, sequence, sha256, seen_at : plus récent catalogue signé accepté, contre un retour en arrière |
| runtimes | id, version, manifest_hash, provider, device, state, last_selftest_at |
| install_tasks | id, target_kind (model), target_id, release, state, body, bytes_done, bytes_total, etag nullable, error_key nullable, created_at, updated_at ; unique(target_kind, target_id, release). La ligne disparaît quand le modèle est prêt ou l'installation annulée. Le chemin d'un fichier importé n'y est jamais écrit |
| profiles | id, name, sha256 unique, écart moyen sur dix teintes de peau, contenu du fichier `.cube`, imported_at, removed_at nullable ; une table retirée reste tant qu'une retouche s'en sert. Les profils ICC d'écran et d'imprimante y sont aussi (16 Mio au plus), reconnus à leur premier octet nul ; en retirer un l'efface. La légende d'une photo n'est pas rangée ici : elle est relue dans le fichier |
| benchmarks | id, runtime_id, model_id nullable, fixture_id, hardware_json (sans numéro de série), result_json, created_at |
| mcp_servers | id, transport, endpoint, version, trust_state, permissions_json, credential_ref nullable |
| workflows | id,name,current_version |
| workflow_versions | id,workflow_id,graph_json,graph_hash,schema_version,created_at |
| batches | id,project_id,plan_json,plan_hash,state,total,created_at,ended_at |
| jobs | id,batch_id nullable,asset_id,revision_id,plan_hash,state,phase,priority,lease_owner,lease_expires,attempt,cancel_requested,error_code,created_at,updated_at |
| job_steps | id,job_id,node_id,state,attempt,idempotency_key unique,request_hash,output_artifact_id,remote_id,started_at,ended_at,error_json |
| guards | id, artifact_id, export_id nullable, artifact_hash, baseline_hash, policy_version, mode, coverage, zone (whole/people/nobody), mask_sha256 nullable, verdict, reasons, drift (écarts mesurés) nullable, checked_at |
| reviews | guard_id, artifact_hash, accepted, reviewed_at ; le dernier avis compte (pas de biométrie) |
| exports | id,job_id,rendition_artifact_id,guard_id,destination,profile_json,state,sha256,created_at,published_at, collision_policy, provenance (rapport demandé à côté du fichier) |
| providers | id,type,config_json,credential_ref,state,version |
| consents | id, plan_hash,scope_json,max_cost_minor,currency,expires_at,revoked_at |
| cost_ledger | id,job_step_id,provider_id,kind,amount_minor nullable,currency,source,status,created_at |
| presets | id,name,kind,schema_version,recipe_json,source,license,favorite |
| extensions | id,version,manifest_json,state,permissions_json |
| settings | key PK,value_json,schema_version,updated_at |
| audit_events | id,correlation_id,kind,subject_id nullable,redacted_payload_json,created_at |
| migrations | version PK, applied_at, checksum |

Index jobs(state,priority,created_at), artifacts(asset_id,revision_id,kind), project_assets(asset_id), collection_assets(asset_id), asset_tags(tag_id), exports(job_id,state), job_steps(job_id,state), cost_ledger(provider_id,created_at), audit(created_at). Recherche par texte simplifié (sans accents ni majuscules) dans une colonne : moins de 300 ms sur 10 000 photos, FTS5 inutile ; aucune recherche faciale. Éviter cascade destructive : références et recettes conservées, retrait explicite soft, garbage collector vérifie références et leases.

## Invariants
Asset physique source immuable, asset peut être dans plusieurs projets. Identique hash n'écrase jamais l'autre emplacement. Déduplication perceptuelle seulement suggestion. Recipe revisions immutable, parent chain ; une photo a une seule recette courante, notée dans `assets` : celle de sa variante ouverte. Enregistrer exige la révision attendue ; une recette identique ne crée rien. Annuler, ou revenir à une étape, crée une nouvelle révision, ramenée aux bornes du jour : l'historique ne perd aucune étape ([ADR-16](../ADR/ADR-16-retouche-0.3.md)). Snapshot de lot référence graph+assets+versions ; ne dépend pas du preset courant. Seul un résultat dont le guard est PASS, ou REVIEW accepté par l'utilisateur, est exportable. `guards` et `reviews` match exact artifact hash; toute modification invalide. Un guard par rendu : deux tailles exportées donnent deux lignes dans `guards`. DB export transaction + publication filesystem : états PREPARING/READY_TO_PUBLISH/PUBLISHED/FAILED ; journal permet reconciler en cas crash après rename. Aucun double output par idem key ; en cas destination existante prompt ou nouveau nom, jamais overwrite source.

## Cache et sauvegarde
Thumbnails et preview dérivés, LRU limité, sécurisés ; fichiers empreinte par content hash + recipe + params + runtime. Originals non dans cache. Staging .partial atomique sur destination volume. Journal durable pour jobs et téléchargements. Nettoyage à idle (skip active/refcount). Sauvegarde automatique dès P2 ([ADR-07](../ADR/ADR-07-sauvegarde.md)). Elle contient aussi l'historique des retouches et les tables de couleurs importées, puisqu'ils sont dans le catalogue. DB backup SQLite Online Backup API (pas copie brute WAL live), integrity_check, manifest version/hash, export optional recipes/presets et assets référencés (photos sur choix explicite). Restaurer après dry-run : migrer une copie, la vérifier, puis la mettre en place à l'ouverture suivante par des changements de nom ; le catalogue remplacé devient une sauvegarde ([ADR-22](../ADR/ADR-22-version-candidate-0.9.md)). Missing source : badge et relocalisation par hash. En cas corruption : ouvrir en lecture seule/restore, jamais reset silencieux. Tests interruption, disque plein, permissions, erreurs Unicode/chemins longs, volumes externes, network share si annoncé.
