# Registre de réalisation

Mis à jour à chaque phase. Les versions 0.1 et 0.2 entament treize fonctions, toutes `PARTIAL` : aucune ne passe tous ses tests avant les phases indiquées. Le code des essais P0, dans `tools/essais_p0/`, est jetable.

- `PARTIAL` : une étape est livrée et testée. `VERIFIED` : tous les tests liés sont passés en entier. `BLOCKED` : le motif est écrit.
- **Livrée en** : phase où la fonction est complète. **Vérifiable en** : phase où son dernier test lié peut passer en entier. T27 et T31, qui portent sur toutes les fonctions, s'ajoutent en P10.
- Chaque section de réglages, format et fournisseur reçoit sa propre sous-ligne au début de la phase concernée.

## Expériences de P0
| ID | Sujet | Statut | Preuve | Conclusion |
|---|---|---|---|---|
| E1 | L'application s'installe-t-elle sans droits administrateur ? | PARTIAL | ADR-08, `scripts/install-test.ps1` | oui, désinstallation comprise ; restent compte standard distinct et PC déconnecté |
| E2 | L'aperçu est-il assez rapide dans la vraie fenêtre ? | VERIFIED | ADR-01 ; `test_ui.py` | oui : 28 à 30 ms p95 pour une cible de 150, sur la machine de référence |
| E3 | Les 16 bits, les RAW et les couleurs sont-ils exacts ? | PARTIAL | ADR-02, ADR-03 | 16 bits et couleurs exacts ; RAW selon l'appareil ; HEIC bloqué (extensions absentes) ; WebP non testé |
| E4 | L'accélération GPU marche-t-elle par Windows ML ? | VERIFIED | ADR-05 | oui sur NVIDIA et Intel, réseau refusé au programme ; AMD non testé |
| E5 | Les workers sont-ils réellement isolés ? | VERIFIED | ADR-04 | oui, GPU compris |
| E6 | Le raccord visage/fond est-il invisible ? | PARTIAL | ADR-06 : 34 cas mesurés | technique validée ; avis de trois personnes attendu |
| E7 | Quels modèles avons-nous le droit de livrer ? | PARTIAL | ADR-11 : fiche par besoin | protection : trouvée ; agrandissement : non réglé |
| E8 | L'interface réelle peut-elle être testée automatiquement ? | VERIFIED | `tools/essais_p0/app/test_ui.py` | oui : ouverture, curseur, bouton, mesure, capture |

## Livrables de P0
| Livrable | Statut | Preuve | Limite |
|---|---|---|---|
| Dépôt Git et contrôle automatique | PARTIAL | `scripts/check.ps1 -EnLigne` : 17 contrôles bons ; 9 pannes volontaires sur 9 détectées le 24-12-2026 | contrôle local ; pas d'exécution sur un serveur, faute d'hébergement choisi |
| Outils verrouillés | VERIFIED | `scripts/setup.ps1`, [toolchain.lock.md](toolchain.lock.md) | - |
| Schémas de contrats | VERIFIED | `cargo test -p tp-protocol` : 13 tests ; [ADR-13](ADR/ADR-13-contrats.md) | commandes de la version 0.1 ; les autres sont écrites dans leur phase |
| Images de test | VERIFIED | `tools/python/fixtures/verify.py` : 64 fichiers relus par d'autres bibliothèques | aucune personne : ne valide pas la détection des visages |

## Fonctions
| ID | Fonction | Entamée en | Livrée en | Vérifiable en | Tests | Statut | Implémentation | Preuve | Blocage |
|---|---|---|---|---|---|---|---|---|---|
| F01 | Bienvenue, tutoriel court, choix stockage, détection GPU/RAM/disque | P1 | P2 | P9 | T01 | PARTIAL | `screens/welcome.tsx`, `screens/settings.tsx` : accueil en trois pages, matériel, langue, place et dossier de travail | essais `scenes`, `ecrans`, `stockage` | - |
| F02 | Import dossiers/fichiers, glisser-déposer, import récursif contrôlé | P1 | P3 | P9 | T02, T26 | PARTIAL | `crates/core/src/import.rs` : JPEG et PNG, par fichier, dossier et sous-dossiers ou dépôt dans la fenêtre | `hostile_files_never_stop_an_import`, `moved_originals_are_found_by_content_only`, essais `une`, `tri`, `lot:500` | - |
| F03 | Photothèque, projets/collections, filtres, recherche, notes, étoiles, flags | P2 | P2 | P7 | T02, T29 | PARTIAL | `crates/core/src/library.rs`, `organize.rs` : projets, albums, albums dynamiques, étiquettes, notes, étoiles, choix, recherche, filtres, retrait, annulation | `everything_can_be_arranged_found_and_undone`, `a_catalogue_of_ten_thousand_from_the_first_version`, essai `tri` | - |
| F04 | Tri intelligent : doublons, flou, exposition, scènes proches | P2 | P6 | P6 | T02, T10 | PARTIAL | `workers/image_worker/src/measure.rs`, `crates/core/src/duplicates.rs` : flou, lumière, copies, ressemblances, rafales ; pas de scènes proches | `the_order_within_a_second_changes_nothing`, essai `doublons` | - |
| F05 | Développement RAW/dématriçage et métadonnées EXIF/IPTC/XMP | P3 | P3 | P3 | T03 | NOT_STARTED | - | - | - |
| F06 | Retouche manuelle globale : lumière, contraste, WB, couleur, courbes, HSL, détail,… | P3 | P3 | P3 | T04, T30, T35 | NOT_STARTED | - | - | - |
| F07 | Masques manuels, sujet/portrait/ciel (si moteur), zones, pinceau, feather, exclusion | P3 | P5 | P5 | T05, T09 | NOT_STARTED | - | - | - |
| F08 | Upscale ×2/×3/×4/×8, long côté 2K/4K/8K/16K, dimensions libres, modes fit/fill/pad | P1 | P5 | P7 | T06, T28, T32 | PARTIAL | `crates/image_core/src/resample.rs`, `crates/core/src/upscale.rs` : ×2 à ×8, grand côté, cadre ; sans IA | `cargo test -p tp-image-core -p tp-image-worker`, essai `lot:500` | - |
| F09 | Denoise chroma/luma, deblur modéré, netteté, deblock, anti-halo, moiré/CA et hot pixels | P3 | P5 | P5 | T07 | NOT_STARTED | - | - | - |
| F10 | IdentityLock Strict / Pro / Restauration, multi-visages, contrôle local | P1 | P5 | P7 | T08, T32, T33, T34 | PARTIAL | `crates/export_guard` : mode Strict sans IA, contrôle de chaque pixel ; aucune détection de visage | `one_photo_from_import_to_export`, essai `une` | - |
| F11 | Portraits (texture, lumière, tonalité), peau naturellement préservée | P4 | P4 | P5 | T08 | NOT_STARTED | - | - | - |
| F12 | Restauration archives, poussières/rayures, taches, recolorisation optionnelle | P5 | P5 | P5 | T09 | NOT_STARTED | - | - | - |
| F13 | Détourage, nettoyage, inpainting, remplacement fond | P5 | P5 | P5 | T09 | NOT_STARTED | - | - | - |
| F14 | Étalonnage pro : LUT, profils, courbes, split tone, histogramme, gamut et soft proof estimatif | P3 | P3 | P6 | T03, T10 | NOT_STARTED | - | - | - |
| F15 | Comparateur A/B, split, côte à côte, clignotement manuel, zoom verrouillé, loupe 1:1,… | P1 | P3 | P3 | T11 | PARTIAL | `viewer.tsx` : volet, côte à côte, original, résultat, zoom, fonds, clavier | essais `une`, `scenes` | - |
| F16 | Presets originaux, catalogue, favoris, import/export JSON, LUT compatibles | P6 | P6 | P6 | T12 | NOT_STARTED | - | - | - |
| F17 | Assistant automatique : diagnostic, suggestions, niveau d'intervention, scores explicables | P6 | P6 | P6 | T13 | NOT_STARTED | - | - | - |
| F18 | Traitement par lots, file, prévisualisation échantillon, réglages adaptatifs, exclusions | P7 | P7 | P7 | T14, T28, T29, T33 | NOT_STARTED | - | - | - |
| F19 | Éditeur visuel de workflows DAG, recettes, branchement suivant diagnostic | P6 | P6 | P6 | T15 | NOT_STARTED | - | - | - |
| F20 | Gestionnaire de modèles locaux : liste, installer, désinstaller, validation, test, versions | P5 | P5 | P7 | T16, T28 | NOT_STARTED | - | - | - |
| F21 | Fournisseurs cloud BYOK, estimation, santé, limites, test de clé et consentement | P8 | P8 | P8 | T17 | NOT_STARTED | - | - | - |
| F22 | Plugins déclaratifs, MCP optionnels, import de workflow | P8 | P8 | P8 | T18 | NOT_STARTED | - | - | - |
| F23 | Export multi-profils JPEG/PNG/TIFF/WebP, profondeur/qualité/ICC/EXIF, nommage | P1 | P7 | P9 | T19, T26, T34 | PARTIAL | `crates/core/src/export.rs` : JPEG et PNG 8 ou 16 bits, qualité, couleurs, informations, noms sans écrasement | `publishing_never_replaces_a_file`, essais `une`, `lot:500` | - |
| F24 | Historique non destructif, variantes, snapshots, copie sélective | P1 | P3 | P3 | T04, T30 | PARTIAL | `crates/core/src/upscale.rs` : révisions enregistrées et résultats successifs par photo | `evicted_results_are_recomputed_identically` | - |
| F25 | Paramètres complets : interface, cache, mémoire, GPU, stockage, confidentialité, clavier,… | P2 | P9 | P9 | T20 | PARTIAL | `screens/settings.tsx`, `crates/core/src/settings.rs` : affichage, bibliothèque, stockage, export, sauvegardes, remise à zéro par section | `settings_last_and_come_back_one_by_one`, essais `reglages`, `stockage` | - |
| F26 | Sauvegarde/restauration catalogue + recettes, relocalisation sources | P2 | P9 | P9 | T20, T26 | PARTIAL | `crates/core/src/backup.rs`, `analyze.rs` : sauvegarde, vérification, originaux retrouvés par contenu ; restauration à la main | `killed_while_saving`, `a_backup_put_back_by_hand_finds_its_thumbnails`, essais `sauvegardes`, `introuvables` | - |
| F27 | Recherche commandes, aide locale, raccourcis, bascule simple/expert, FR/EN | P2 | P9 | P9 | T01, T21 | PARTIAL | `palette.tsx`, `screens/help.tsx` : recherche d'actions, aide, raccourcis, simple ou expert, français et anglais | essais `ecrans`, `scenes` | - |
| F28 | Installation Windows, MAJ signées, désinstallation et export diagnostics | P1 | P9 | P9 | T22 | PARTIAL | `scripts/build.ps1` : installateur sans droits administrateur, non signé | `scripts/install-test.ps1` : 18 points | - |
| F29 | Provenance export : dimensions, opérations, moteur/version, mode identité et synthèse | P4 | P4 | P4 | T23 | NOT_STARTED | - | - | - |
| F30 | Benchmark local, facturation usage (sans vente imposée), journal de jobs | P7 | P8 | P8 | T14, T24 | NOT_STARTED | - | - | - |
| F31 | Fonction « Rendu appareil » et rendu series | P6 | P6 | P6 | T10 | NOT_STARTED | - | - | - |
| F32 | Mode documentaire/institutionnel | P4 | P4 | P5 | T08, T25 | NOT_STARTED | - | - | - |
| F33 | Panneau de contrôle qualité | P4 | P4 | P5 | T08, T23 | NOT_STARTED | - | - | - |
| F34 | Outils composition : orientation, recadrage, redressement, ratio social, grille | P3 | P3 | P3 | T05 | NOT_STARTED | - | - | - |
| F35 | Export presse & réseaux, nommage, planches-contact d'aperçus | P7 | P7 | P7 | T19, T34 | NOT_STARTED | - | - | - |

## Livrables de P1
| Livrable | Statut | Preuve | Limite |
|---|---|---|---|
| Installateur 0.1 | PARTIAL | `scripts/build.ps1`, puis `scripts/install-test.ps1` : 18 points bons sur 18, aucune connexion en 25 s | non signé ; un seul ordinateur |
| Essais de l'application réelle | VERIFIED | `tools/python/ui/parcours.py` : 11 essais bons sur la version installée, dont 100 et 500 photos | images calculées seulement |

## Points attendus du titulaire
| ID | Besoin | Utile à partir de | Statut |
|---|---|---|---|
| H1 | Usage prévu : vente, diffusion gratuite ou usage interne | P0 (E7) | en attente ; vente supposée |
| H2 | Pays et nom juridique de l'éditeur | P5 (démarche de signature) | en attente |
| H3 | Vingt photos d'essai avec personnes, autorisées par écrit | P0 (E6) | en attente |
| H4 | Jeu de portraits variés, autorisés par écrit | P4 | en attente |
| H5 | Fichiers RAW des appareils réellement utilisés | P3 | en attente |
| H7 | Extensions Windows HEIF (gratuite) et HEVC (environ 1 €), si les photos d'iPhone comptent | P3 | en attente |
| H8 | Accord pour créer un compte Windows d'essai, et couper Internet quelques minutes | diffusion hors de cet ordinateur | en attente |
| H6 | Clé et budget d'un fournisseur cloud, si souhaité | P8 | facultatif |
