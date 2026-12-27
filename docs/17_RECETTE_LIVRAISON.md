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

## État au 26 décembre 2026, avec la version 0.9
La recette est passée sur ce qui existe, sur un seul ordinateur. **La 1.0 n'est pas prononcée** : il reste les lignes « bloqué » ci-dessous. Détail des essais : [doc 16](16_PLAN_IMPLEMENTATION.md) ; limites : [KNOWN_LIMITATIONS.md](../KNOWN_LIMITATIONS.md).

| Démonstration | État | Ce qui manque |
|---|---|---|
| 1. Installation | en partie | essayée sans droits administrateur, sur l'ordinateur de développement. Bloqué : ordinateur neuf, hors connexion, compte Windows standard |
| 2. Import | en partie | JPEG, PNG, TIFF, WebP et 10 RAW réels lus. HEIC lu sur des fichiers calculés, pas encore sur une vraie photo ; aucun CR3 ni RAF d'un appareil reconnu |
| 3. Retouche | bon | - |
| 4. IdentityLock | en partie | la tête garde chaque bit, et aucune voie essayée ne contourne la règle. Bloqué : portraits variés autorisés, regardés par des personnes. Mode Restauration absent : aucun modèle de visage aux droits clairs |
| 5. 4K, 8K, 16K | bon | dimensions relues dans le fichier ; qualité jamais jugée à l'œil |
| 6. Lots de 100 et 500 | bon | images calculées seulement |
| 7. Styles et enchaînements | bon | - |
| 8. Modèles | en partie | modèles livrés et importés. Bloqué : catalogue en ligne, sans clé d'éditeur ; carte AMD |
| 9. Service externe | en partie | essayé avec un faux service. Bloqué : aucune vraie clé |
| 10. Extensions et outils | bon | serveur d'outils d'essai seulement |
| 11. Export | en partie | relu par d'autres bibliothèques et par Windows. Aucun fichier d'imprimeur essayé |
| 12. Réglages, sauvegarde, mises à jour | en partie | mise à jour et retour en arrière essayés avec une clé d'essai. Bloqué : la vraie clé et l'adresse |

| Avant de prononcer la 1.0 | Qui |
|---|---|
| Licence gratuite Visual Studio Community : acceptée le 27-12-2026 | fait |
| Conditions d'utilisation jointes au dossier et acceptées par l'ami avant d'installer | l'ami |
| Installation et premiers essais sur l'ordinateur de l'ami | l'ami, avec le titulaire |
| Portraits autorisés, et avis de trois personnes sur le raccord et le détail ajouté | titulaire et son ami |
| Trois vraies photos d'iPhone, dont une prise debout : sens et couleurs justes | à faire |
| Disque plein, dossier réseau : seulement si l'ami s'en sert | à demander à l'ami |
| Service externe avec une vraie clé | facultatif : sinon « non qualifié » reste affiché |

L'application est offerte à une seule personne ([ADR-25](../ADR/ADR-25-remise-a-une-personne.md)). Le certificat de signature, les clés de mise à jour et de catalogue, et la politique de confidentialité relue par un juriste ne sont plus exigés. Ils le redeviennent pour une vente ou une diffusion au public.

## Go/No-Go
No-Go : bypass identité, écrasement/fuite source, upload non consenti, RCE/secret/perte catalogue, faux résultat, poids sans droits, coût non consenti, fonctions centrales manquantes/installateur inutilisable. Fournisseurs sans clé : non qualifiés et mentionnés honnêtement, test contractuel sans prétendre test réel. Droit externe manquant : substitut autorisé ou blocage soumis au titulaire. Objectifs UX/perf non atteints chiffrés et soumis avant release.
