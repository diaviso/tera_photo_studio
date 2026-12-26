# 14 — Stratégie qualité et tests d'acceptation

## Infrastructure
Rust cargo test + clippy, TypeScript typecheck, Biome et essais Node (`node --test`), images de test relues en Python par d'autres bibliothèques (Pillow, OpenCV, tifffile), fixtures synthétiques et sous licence. Les réglages de la 0.3 sont vérifiés dans les essais Rust par des valeurs connues ; leur comparaison à une référence NumPy/OpenCV, voulue par l'[ADR-01](../ADR/ADR-01-stack.md), reste à faire avec T07. Contrat JSON Schema tests shared across TS/Rust, tests snapshot migration. E2E UI Tauri sur Windows via tooling WebDriver qualifié en P0 (expérience E8 ; pilote Edge de même version que WebView2) ; tests Playwright en dev WebView/mocks seulement pour logique UI, jamais preuve d'installation. Tests integration exécutent workers réels. Simulations réseau par serveur test local dans tests isolés, jamais en production. Test provider réel seulement compte/clé autorisés, budget explicite et fixture non personnelle. Enregistrer commande, OS, versions, résultat et preuve.

**Essais de l'application réelle**, livrés en P1 et complétés à chaque phase : `python -I tools/python/ui/parcours.py <programme> <pilote Edge> <dossier de travail> <essais…>`. Ils cliquent dans l'application construite, avec de vraies boîtes Windows, des images calculées et des données à part. Seul `brut` ouvre de vraies photos : des RAW du domaine public, gardés hors du dépôt. Chaque essai vérifie à la fin que le programme est sorti de la mémoire, pas seulement que sa fenêtre a disparu. Plusieurs essais peuvent tourner ensemble, chacun dans son dossier de travail, sauf `deux`, qui cherche une fenêtre par son titre.

| Essai | Ce qu'il prouve |
|---|---|
| `une` | import, agrandissement, comparaison, export ; pixels affichés et fichier relus |
| `deux` | une seconde ouverture rend la main à la première |
| `annuler` | lot annulé puis relancé, rien de perdu ni en double |
| `coupure` | arrêt brutal en plein lot, reprise, aucun fichier partiel |
| `fermer` | question avant de quitter pendant un travail |
| `arret` | Windows ferme toutes les fenêtres du programme : il sort vraiment |
| `affichage` | le programme d'affichage s'arrête, la page revient |
| `lot:N` | N photos importées, agrandies, exportées ; originaux inchangés |
| `scenes`, `captures:fr`, `captures:en` | images des écrans et des six onglets du Studio, tailles, thèmes, langues, 200 % ; aucun texte coupé |
| `tri` | cent fichiers : étoiles, choix, étiquettes, albums, projets, recherche, retrait, annulation ; tout est retrouvé après fermeture |
| `doublons` | ressemblances, rafales, copies : comparer, garder la meilleure, annuler |
| `introuvables` | dossier déplacé et renommé : photos retrouvées par leur contenu, jamais par leur nom |
| `reglages`, `stockage` | réglages gardés puis remis à zéro ; images de travail dans un autre dossier |
| `sauvegardes` | sauvegarde ici et ailleurs ; copie abîmée refusée |
| `ecrans` | photothèque, du plus petit écran au plus grand, deux langues |
| `ancien` | vrai catalogue de la version 0.1 repris, avec une copie faite avant |
| `retouche` | réglages, borne tenue, annulation, collage sur une autre photo, réouverture ; la même photo dans quatre formats |
| `cadre` | quart de tour, cadre tiré, carré, redressement : la taille annoncée est celle du fichier |
| `zones` | fermées tant qu'une personne peut être là ; dégradé, pinceau ; la protection remise les retire |
| `brut` | trois vrais RAW importés, un réglé puis exporté en TIFF ; lancer d'abord `tools/libraw/fichiers.py` |
| `apercu` | T35 : temps entre un curseur et la photo redessinée, photo de 24 mégapixels |

## Corpus
Les images calculées existent : [fixtures](../fixtures/README.md), 69 fichiers avec empreinte et comportement attendu. Treize vrais RAW du domaine public s'y ajoutent, hors du dépôt. Les portraits restent à réunir (H3, H4). `cargo test -p tp-core --test dossier -- --ignored --nocapture`, avec `TP_PHOTOS`, passe un dossier de photos dans toute la chaîne et n'en donne que des nombres.

Gradients 16 bits, color chart calibrée, checkerboard, edges anti-ringing, texte, bruit synthétique, compression, moiré, alpha, EXIF 1–8, RAW sous licence, TIFF malformés, images très larges, grayscale. Portraits consentis/synthétiques diversifiés, scènes foule, groupe, profil, cheveux, basse lumière, archives ; régions protégées manuelles de référence ; pas de base biométrique. Ground truth : haute résolution dégradée avec downsample/noise/compression reproductible ; PSNR/SSIM après alignement. Revue humaine : fidélité visages, artefacts, couleurs, détails, grain. Pas de seuil marketing arbitraire.

## Matrice de traçabilité
| Test | Exigences | Action/assertion |
|---|---|---|
| T01 | F01,F27 | clean install offline, FR/EN, aucun compte, démarrage aide, préférences |
| T02 | F02,F03,F04 | import 100 fichiers, Unicode, doublons hash/pHash, tags/recherche/pagination ; source SHA stable |
| T03 | F05,F14 | RAW fixtures, EXIF orientation, ICC, ramp 16-bit roundtrip ; unsupported reason |
| T04 | F06,F24 | modifier chaque slider, neutre, undo/redo, branch, persist et reopen ; preview/export match |
| T05 | F07,F34 | pinceau/feather/crop/rotate, mask normalized, transforms ; pas de clipping UI |
| T06 | F08 | 3000×2000 -> 3840×2560, 8K, 16K matériel qualifié, ×2/3/4/8, pad/fill explicit ; read-back |
| T07 | F09 | bruit, flou, block, halos, hot pixels avec vérité terrain ; artefacts signalés |
| T08 | F10,F11,F32,F33 | I01–I12 doc 05 ; strict inner equal baseline, no face input, fail closed, carnation |
| T09 | F07,F12,F13 | masque assisté sujet/ciel éditable ; nettoyage et restauration consentie ; interdit sur mask/doc ; review export |
| T10 | F04,F14,F31 | LUT identité et LUT connue, WB/ICC, profil créatif non simulation capteur ; cohortes |
| T11 | F15 | split, zoom sync, différentes résolutions, 100 %, keyboard |
| T12 | F16 | preset roundtrip, intensité 0, invalid JSON/LUT, version conflict, override denied |
| T13 | F17 | diagnostic explicable, unknown fallback, sample, no cost/network sans accord |
| T14 | F18,F30 | batch 500 synthétique, pause/cancel/restart/kill, retries, no duplicate publish |
| T15 | F19 | DAG cycles/unknown node/ports rejet ; condition unknown, dry-run no network, plan pinned |
| T16 | F20 | catalog signed, wrong hash/zip-slip/low disk/runtime, atomic rollback, selftest |
| T17 | F21 | contrat mock + test clé autorisée ; 401/429/500/timeouts, unknown remote, consent/budget |
| T18 | F22 | permissions, MCP injection, denied filesystem/network, no shell ; safe extension allowed |
| T19 | F23,F35 | JPEG/PNG/TIFF/WebP, alpha, ICC, GPS, noms réservés, collisions, disque plein, planche contact |
| T20 | F25,F26 | all settings persist and work ; backup/restore migrations, source relink, reset granulaire |
| T21 | F27 | FR/EN long strings, 125/150/200% DPI, reduced motion, keyboard, screen reader |
| T22 | F28 | Windows user standard, install/uninstall/update tamper/rollback, offline and missing pack |
| T23 | F29,F33 | provenance actual, no biometrics, candidate rejected |
| T24 | F30 | benchmark actual runs, unknown metrics, timestamps, cost reconciliation |
| T25 | F32 | documentaire interdit inpainting, face model, semantic edits via IPC |
| T26 | F02,F23,F26 | path traversal/UNC/junction/hardlink, source changed, invalid EXIF, resource limits |
| T27 | Tous | sources hashes before/after et crash, secrets/log scan, local-only network capture |
| T28 | F18,F20,F08 | CPU et GPU, OOM fallback, adaptive tiles/seams, power/resume |
| T29 | F03,F18 | catalogue synthetic 10k, 500 jobs, memory and responsiveness |
| T30 | F06,F24 | deterministic classic rerender, migration recipe, model pin, stale preview ignored |
| T31 | Tous | captures dark/light 1440x900, 1280x720, 1920x1080 plus DPI, aucun overlap/clipping |
| T32 | F08,F10 | I13 : raccord visage/fond invisible à 100 %, mesure sous la cible, réduction automatique du détail IA |
| T33 | F10,F18 | I14 : lot mixte terminé sans intervention, états de couverture corrects, confirmation groupée |
| T34 | F10,F23,F35 | I15 : un contrôle par rendu, filigrane refusé sur visage, `upscaleOnly` respecté |
| T35 | F06 | aperçu : p95 < 150 ms à 1600×1067 dans l'application réelle ; aperçu et export concordants |

## Gates objectifs
- Unit : politique/permission, state machine, path, pixel geometry, schema ; toutes branches de refus et crash couvertes.
- Integration : import→worker→guard→export→read-back ; test par format annoncé.
- E2E : T01, T02, T04, T08, T14, T16, T17, T20, T21, T22, T33, T34 sur Windows ; preuve logs et captures. Calendrier des tests : doc 16.
- Security : dépendances/secret scan, SBOM, unsigned update/hash rejection, forbidden export/egress ; défauts critiques/élevés corrigés.
- Perf : métriques doc 13 ; objectif non atteint -> limite documentée.
- Visage : aucune violation dure I01..I15 ; un test par cellule de la matrice du doc 19 ; revue diversité ; fuite input=stop release.
- Licence : code/poids originaux versionnés, APPROVED pour distribution ou désactivés ; notices.

## Critères numériques
Comparer baseline et candidate dans même espace/geometry, inner equality stricte pré-encode sur intermédiaire ; export lossy : tolérance mesurée par rapport à encode baseline. Déterminisme SHA exact pour lossless déterministe, sinon tolérance calibrée. SR : PSNR/SSIM avec vérité terrain, halos/texture revue, comparaison resize classique ; métrique seule ne prouve pas qualité. Couleur : ΔE00 chart indépendante, comparer objectif fixé avant test. Tester gamma/alpha. Versionner seuils et corpus après expérimentation. Pas de seuil biométrique universel.
## Rapport
ID, exigences, commit, OS/build, runtime/provider/model, fixture provenance, commande, attendu, mesuré, verdict PASS/FAIL/BLOCKED, preuves expurgées. Ticket repro/correctif/re-test. Gate global aucun obligatoire non vérifié sauf intégration bloquée par autorisation matérielle/API explicitement signalée et non annoncée fonctionnelle sans preuve. Core local obligatoire.
