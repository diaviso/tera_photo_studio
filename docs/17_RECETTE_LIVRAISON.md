# 17 — Recette finale et définition de terminé

## Livrables
Dépôt complet (source frontend, Rust, workers, schemas, migrations, fixtures autorisées, ressources originales, scripts, docs), lockfiles, ADR, registre. Installateur autonome Windows core, packs modèles/runtimes approuvés ; manifeste hashes/signatures et statut réel. Guides FR/EN installation, Simple/Expert, IdentityLock, lots, modèles, API/MCP, stockage, recovery. Rapport tests, captures réelles thèmes/tailles, benchmarks hardware, support et limites. SBOM, licences code/poids, NOTICE et privacy policy ; aucun secret/photo privée.

## Démonstration devant titulaire
1. VM Windows propre offline utilisateur standard, sans Node/Python : installer, lancer, créer projet, interface fluide.
2. Import RAW supporté, JPEG, PNG alpha, TIFF, 10+ photos avec portraits ; EXIF, doublons, tri.
3. Auto naturel, avant/après 1:1, régler chaque slider, undo et reopen.
4. IdentityLock : portrait foncé, cheveux crépus, foule, visage petit, faible qualité ; masks, fallback et baseline ; aucun effet de collage entre visage et fond à 100 %. Tentative override preset/IPC refusée. SHA source inchangé. Pro/restauration uniquement sur choix, revue et provenance. Documentaire refuse altération sémantique.
5. 4K/8K/16K : read-back dimensions/ratio/ICC, pas preview seule, matériel qualifié.
6. Lots 100 puis 500 : un lot mené sans aucune intervention, un autre avec confirmation groupée ; sample, institutionnel, pause, kill, reprendre, erreur et retry, rapport, collisions, aucun double export.
7. Presets/Workflows : créer/versionner/import/export, DAG branchement et cycle refusé, slash, ratios, planche.
8. Moteurs : licence/taille, installer pack approved, self-test, benchmark, exécuter, comparer, remove, offline. Mauvais hash/OOM.
9. Cloud : clé et budget autorisés, auth, estimation, consentement, job réel, cancel/reconcile ; sans clé non configuré. Strict sans upload visage ni fallback silencieux.
10. Extensions/MCP : déclaratif, approbation, outil malveillant rejeté, revoke/disable. Local arbitraire non isolable refusé.
11. Export JPEG web/TIFF archive/PNG alpha, relire, metadata/ICC/provenance.
12. Paramètres tous, thème/langue/DPI/clavier, cache/budget/GPU, privacy, backup, restore, update tamper/uninstall.

## Check-list release
- [ ] F01–F35 tests/états ; aucun bouton vide, core local complet.
- [ ] I01–I15, T01–T35 preuves ; matrice du doc 19 testée cellule par cellule ; critique = pas de release.
- [ ] Aucun original modifié ni candidate non gardé exporté.
- [ ] Tests visages diversifiés, limites et synthèse affichées.
- [ ] Aucune fuite réseau, secret ni données biométriques persistées.
- [ ] Formats/GPU annoncés testés et dimensions 4K/8K/16K exactes.
- [ ] Licences approuvées, SBOM/NOTICE, packs signés.
- [ ] Clean install offline, update/rollback, standard user.
- [ ] UI screenshots, accessibilité, FR/EN.
- [ ] Backup restauration vérifiée, audit export durable.
- [ ] Guides/limites/support réel et procédure recovery.
- [ ] Signatures, manifests, hashes, archives vérifiés.

## Go/No-Go
No-Go : bypass identité, écrasement/fuite source, upload non consenti, RCE/secret/perte catalogue, faux résultat, poids sans droits, coût non consenti, fonctions centrales manquantes/installateur inutilisable. Fournisseurs sans clé : non qualifiés et mentionnés honnêtement, test contractuel sans prétendre test réel. Droit externe manquant : substitut autorisé ou blocage soumis au titulaire. Objectifs UX/perf non atteints chiffrés et soumis avant release.
