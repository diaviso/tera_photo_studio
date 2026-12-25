# Registre de réalisation

Mis à jour à chaque phase. Les versions 0.1 à 0.4 entament vingt-trois fonctions, toutes `PARTIAL` : aucune ne passe encore tous ses tests. Sept devaient être complètes en 0.3 (F02, F05, F06, F14, F15, F24, F34) ; ce qui leur manque est dans le [bilan de P3](docs/16_PLAN_IMPLEMENTATION.md#bilan-de-p3). Le code des essais P0, dans `tools/essais_p0/`, est jetable.

- `PARTIAL` : une étape est livrée et testée. `VERIFIED` : tous les tests liés sont passés en entier. `BLOCKED` : le motif est écrit.
- **Livrée en** : phase où la fonction est complète. **Vérifiable en** : phase où son dernier test lié peut passer en entier. T27 et T31, qui portent sur toutes les fonctions, s'ajoutent en P10.
- Chaque section de réglages, format et fournisseur reçoit sa propre sous-ligne au début de la phase concernée.

## Expériences de P0
| ID | Sujet | Statut | Preuve | Conclusion |
|---|---|---|---|---|
| E1 | L'application s'installe-t-elle sans droits administrateur ? | PARTIAL | ADR-08, `scripts/install-test.ps1` | oui, désinstallation comprise ; restent compte standard distinct et PC déconnecté |
| E2 | L'aperçu est-il assez rapide dans la vraie fenêtre ? | VERIFIED | ADR-01 ; `test_ui.py` | oui : 28 à 30 ms p95 pour une cible de 150, sur la machine de référence |
| E3 | Les 16 bits, les RAW et les couleurs sont-ils exacts ? | PARTIAL | ADR-02, ADR-03 ; `workers/image_worker/tests/formats.rs`, `raw.rs` | 16 bits, TIFF, WebP et couleurs exacts ; RAW : 10 fichiers réels lus sur 13, 3 refusés car trop récents ; aucun CR3 ni RAF d'un appareil reconnu ; HEIC `BLOCKED` (extensions absentes de ce Windows N) |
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
| Schémas de contrats | VERIFIED | `cargo test -p tp-protocol` : 13 tests ; [ADR-13](ADR/ADR-13-contrats.md) | commandes des versions 0.1 à 0.4 ; les autres sont écrites dans leur phase |
| Images de test | VERIFIED | `tools/python/fixtures/verify.py` : 69 fichiers relus par d'autres bibliothèques | aucune personne : ne valide pas la détection des visages |

## Fonctions
| ID | Fonction | Entamée en | Livrée en | Vérifiable en | Tests | Statut | Implémentation | Preuve | Blocage |
|---|---|---|---|---|---|---|---|---|---|
| F01 | Bienvenue, tutoriel court, choix stockage, détection GPU/RAM/disque | P1 | P2 | P9 | T01 | PARTIAL | `screens/welcome.tsx`, `screens/settings.tsx` : accueil en trois pages, matériel, langue, place et dossier de travail | essais `scenes`, `ecrans`, `stockage` | - |
| F02 | Import dossiers/fichiers, glisser-déposer, import récursif contrôlé | P1 | P3 | P9 | T02, T26 | PARTIAL | `crates/core/src/import.rs` : JPEG, PNG, TIFF, WebP et RAW, par fichier, dossier et sous-dossiers ou dépôt dans la fenêtre | `hostile_files_never_stop_an_import`, `moved_originals_are_found_by_content_only`, `every_tiff_variant_gives_the_same_pixels`, `webp_opens_upright_and_an_animation_is_refused`, essais `une`, `tri`, `lot:500`, `brut` | HEIC : extensions de Microsoft absentes |
| F03 | Photothèque, projets/collections, filtres, recherche, notes, étoiles, flags | P2 | P2 | P7 | T02, T29 | PARTIAL | `crates/core/src/library.rs`, `organize.rs` : projets, albums, albums dynamiques, étiquettes, notes, étoiles, choix, recherche, filtres, retrait, annulation | `everything_can_be_arranged_found_and_undone`, `a_catalogue_of_ten_thousand_from_the_first_version`, essai `tri` | - |
| F04 | Tri intelligent : doublons, flou, exposition, scènes proches | P2 | P6 | P6 | T02, T10 | PARTIAL | `workers/image_worker/src/measure.rs`, `crates/core/src/duplicates.rs`, `cohorts.rs` : flou, lumière, copies, ressemblances, rafales, scènes à accorder | `the_order_within_a_second_changes_nothing`, `a_scene_ends_with_time_or_light`, essais `doublons`, `accorder` | - |
| F05 | Développement RAW/dématriçage et métadonnées EXIF/IPTC/XMP | P3 | P3 | P3 | T03 | PARTIAL | `crates/raw`, `workers/image_worker/src/raw.rs` : développement par LibRaw, lumière notée par l'appareil, orientation, EXIF ; ni IPTC, ni XMP | `real_raw_files_1` à `real_raw_files_4`, `a_raw_photo_goes_all_the_way`, `a_replaced_raw_reader_is_never_loaded`, essai `brut` | CR3 et RAF : aucun fichier d'un appareil reconnu |
| F06 | Retouche manuelle globale : lumière, contraste, WB, couleur, courbes, HSL, détail,… | P3 | P3 | P3 | T04, T30, T35 | PARTIAL | `crates/image_core/src/tone.rs`, `spatial.rs`, `develop.rs`, `panels/retouch.tsx` : lumière, balance, couleur, courbes, mélangeur, détail, vignette, grain, perspective ; pas de pipette | `neutral_recipe_returns_the_photo_untouched`, `every_light_setting_keeps_the_order_of_greys`, `a_reduced_preview_looks_like_the_final_image`, essais `retouche`, `apercu` | - |
| F07 | Masques manuels, sujet/portrait/ciel (si moteur), zones, pinceau, feather, exclusion | P3 | P5 | P5 | T05, T09 | PARTIAL | `crates/image_core/src/mask.rs`, `panels/zones.tsx` : dégradé, ovale, pinceau, gomme, inversion ; ni sujet, ni ciel, ni zone coloriée sur la photo ; fermé tant qu'une personne peut être là | `a_brush_paints_erases_and_fades_at_its_edge`, `gradients_are_full_on_one_side_and_absent_on_the_other`, essai `zones` | - |
| F08 | Upscale ×2/×3/×4/×8, long côté 2K/4K/8K/16K, dimensions libres, modes fit/fill/pad | P1 | P5 | P7 | T06, T28, T32 | PARTIAL | `crates/image_core/src/resample.rs`, `crates/core/src/upscale.rs` : ×2 à ×8, grand côté, cadre, à partir de la photo retouchée ; `crates/enhance`, `crates/core/src/enhance.rs`, `workers/ai_worker/src/upscaler.rs` : IA autour des personnes, ×2 et ×4, sans écran ; ni marges ni remplissage | `cargo test -p tp-image-core -p tp-image-worker`, `a_photo_is_edited_enlarged_and_exported`, essais `une`, `lot:500` | - |
| F09 | Denoise chroma/luma, deblur modéré, netteté, deblock, anti-halo, moiré/CA et hot pixels | P3 | P5 | P5 | T07 | PARTIAL | `crates/image_core/src/spatial.rs` : bruit, netteté, défloutage, carrés du JPEG, franges colorées, points brillants ; pas de moiré ; seul l'effet sur le bruit est mesuré | `noise_goes_away_and_edges_stay`, `the_same_pixel_never_depends_on_how_the_work_is_cut` | - |
| F10 | IdentityLock Strict / Pro / Restauration, multi-visages, contrôle local | P1 | P5 | P7 | T08, T32, T33, T34 | PARTIAL | `crates/core/src/policy.rs`, `mode.rs`, `guard.rs`, `crates/export_guard` : Strict, Pro et Documentaire, plusieurs personnes, contrôle par pixel ; Restauration et vrais visages en P5 | `crates/core/tests/modes.rs`, `protection.rs`, `people.rs`, essais `personnes`, `modes` | - |
| F11 | Portraits (texture, lumière, tonalité), peau naturellement préservée | P4 | P4 | P5 | T08 | PARTIAL | `crates/people`, `workers/ai_worker`, `crates/core/src/finder.rs`, `people.rs`, `panels/people.tsx` : têtes et cheveux trouvés et protégés, retouche plus douce sur les personnes ; aucun vrai visage essayé | `in_strict_a_person_keeps_every_bit_down_to_the_file`, `a_person_is_followed_when_the_photo_is_turned_or_resized`, `a_pro_result_far_from_the_photo_waits_for_the_user`, essais `personnes`, `modes` | - |
| F12 | Restauration archives, poussières/rayures, taches, recolorisation optionnelle | P5 | P5 | P5 | T09 | PARTIAL | `crates/image_core/src/repair.rs`, `panels/repair.tsx` : poussières, rayures et taches effacées au pinceau avec la matière de la photo ; pas de recolorisation | `a_spot_and_a_long_scratch_disappear`, `nothing_is_ever_taken_from_a_protected_person`, essai `reparer` | - |
| F13 | Détourage, nettoyage, inpainting, remplacement fond | P5 | P5 | P5 | T09 | PARTIAL | `crates/image_core/src/repair.rs` : nettoyage au pinceau, jamais sur une personne protégée ; une zone devient transparente ou d'une couleur (`Fill`) | `only_the_painted_place_changes_and_a_copy_is_exact`, `a_replaced_background_leaves_people_whole`, essai `reparer` | - |
| F14 | Étalonnage pro : LUT, profils, courbes, split tone, histogramme, gamut et soft proof estimatif | P3 | P3 | P6 | T03, T10 | PARTIAL | `crates/image_core/src/lut.rs`, `crates/core/src/profiles.rs` : tables `.cube`, courbes, virage partiel, histogramme, zones sans détail ; ni profil ICC importé, ni alerte de couleurs perdues, ni épreuve à l'écran | `identity_and_known_tables`, `one_dimension_and_domain`, `a_colour_table_is_imported_used_and_removed` | - |
| F15 | Comparateur A/B, split, côte à côte, clignotement manuel, zoom verrouillé, loupe 1:1,… | P1 | P3 | P3 | T11 | PARTIAL | `viewer.tsx` : volet, côte à côte, avant et après d'une touche, original, résultat au choix, zoom, taille réelle, fonds, clavier ; pas de cartes de zones | essais `une`, `scenes`, `captures` | - |
| F16 | Presets originaux, catalogue, favoris, import/export JSON, LUT compatibles | P6 | P6 | P6 | T12 | PARTIAL | `crates/core/src/presets.rs`, `panels/styles.tsx` : seize styles originaux, dosage, favoris, styles personnels, fichiers `.terapreset`, tables `.cube` | `a_preset_is_tried_kept_and_undone_everywhere`, `personal_presets_travel_as_files`, essai `styles` | - |
| F17 | Assistant automatique : diagnostic, suggestions, niveau d'intervention, scores explicables | P6 | P6 | P6 | T13 | PARTIAL | `crates/core/src/suggest.rs`, `panels/assistant.tsx` : mesures dites, propositions, un clic pour appliquer ou retirer ; seuils réglés sur des images calculées | `a_good_photo_needs_nothing`, `what_is_already_set_is_left_alone`, essai `assistant` | - |
| F18 | Traitement par lots, file, prévisualisation échantillon, réglages adaptatifs, exclusions | P7 | P7 | P7 | T14, T28, T29, T33 | NOT_STARTED | - | - | - |
| F19 | Éditeur visuel de workflows DAG, recettes, branchement suivant diagnostic | P6 | P6 | P6 | T15 | PARTIAL | `crates/core/src/flows.rs`, `flow_run.rs`, `screens/flows.tsx` : onze modèles, éditeur, conditions, essai, versions, fichiers `.teraflow` | `crates/core/tests/flows.rs`, essai `enchainements` | - |
| F20 | Gestionnaire de modèles locaux : liste, installer, désinstaller, validation, test, versions | P5 | P5 | P7 | T16, T28 | PARTIAL | `crates/core/src/hub`, `screens/models.tsx` : installer, essayer, revenir à la version précédente, importer ; catalogue en ligne fermé faute de clé | `crates/core/tests/models.rs`, essai `modeles` | - |
| F21 | Fournisseurs cloud BYOK, estimation, santé, limites, test de clé et consentement | P8 | P8 | P8 | T17 | NOT_STARTED | - | - | - |
| F22 | Plugins déclaratifs, MCP optionnels, import de workflow | P8 | P8 | P8 | T18 | NOT_STARTED | - | - | - |
| F23 | Export multi-profils JPEG/PNG/TIFF/WebP, profondeur/qualité/ICC/EXIF, nommage | P1 | P7 | P9 | T19, T26, T34 | PARTIAL | `crates/core/src/export.rs` : JPEG, WebP sans perte, PNG et TIFF en 8 ou 16 bits, quatre espaces de couleur, informations, noms sans écrasement ; pas de modèle de nom au choix | `publishing_never_replaces_a_file`, `every_lossless_export_comes_back_identical`, `a_tiff_or_webp_export_keeps_the_shot_but_not_the_place`, essais `une`, `lot:500`, `retouche` | - |
| F24 | Historique non destructif, variantes, snapshots, copie sélective | P1 | P3 | P3 | T04, T30 | PARTIAL | `crates/core/src/recipe.rs`, `retouch/session.ts`, `panels/history.tsx` : historique complet, retour à une étape, annuler et refaire, réglages copiés d'une photo à l'autre ; ni variantes, ni choix des réglages à coller | `a_photo_is_edited_enlarged_and_exported`, `evicted_results_are_recomputed_identically`, essai `retouche` | - |
| F25 | Paramètres complets : interface, cache, mémoire, GPU, stockage, confidentialité, clavier,… | P2 | P9 | P9 | T20 | PARTIAL | `screens/settings.tsx`, `crates/core/src/settings.rs` : affichage, bibliothèque, stockage, export, sauvegardes, remise à zéro par section | `settings_last_and_come_back_one_by_one`, essais `reglages`, `stockage` | - |
| F26 | Sauvegarde/restauration catalogue + recettes, relocalisation sources | P2 | P9 | P9 | T20, T26 | PARTIAL | `crates/core/src/backup.rs`, `analyze.rs` : sauvegarde, vérification, originaux retrouvés par contenu ; restauration à la main | `killed_while_saving`, `a_backup_put_back_by_hand_finds_its_thumbnails`, essais `sauvegardes`, `introuvables` | - |
| F27 | Recherche commandes, aide locale, raccourcis, bascule simple/expert, FR/EN | P2 | P9 | P9 | T01, T21 | PARTIAL | `palette.tsx`, `screens/help.tsx` : recherche d'actions, aide, raccourcis, simple ou expert, français et anglais | essais `ecrans`, `scenes` | - |
| F28 | Installation Windows, MAJ signées, désinstallation et export diagnostics | P1 | P9 | P9 | T22 | PARTIAL | `scripts/build.ps1` : installateur sans droits administrateur, non signé | `scripts/install-test.ps1` : 18 points | - |
| F29 | Provenance export : dimensions, opérations, moteur/version, mode identité et synthèse | P4 | P4 | P4 | T23 | PARTIAL | `crates/core/src/provenance.rs`, `panels/guard.tsx` : rapport à l'écran et à côté du fichier ; pas signé | `crates/core/tests/provenance.rs`, essai `modes` | - |
| F30 | Benchmark local, facturation usage (sans vente imposée), journal de jobs | P7 | P8 | P8 | T14, T24 | NOT_STARTED | - | - | - |
| F31 | Fonction « Rendu appareil » et rendu series | P6 | P6 | P6 | T10 | PARTIAL | `crates/core/presets/render-*.terapreset`, `cohorts.rs` : quatre rendus originaux, sans nom de marque ; lumière et balance accordées dans une série | `every_shipped_preset_is_read_and_distinct`, `a_dark_warm_photo_joins_its_reference`, essai `accorder` | - |
| F32 | Mode documentaire/institutionnel | P4 | P4 | P5 | T08, T25 | PARTIAL | `crates/core/src/mode.rs`, `policy.rs` : tout changement de contenu refusé, sortie du mode confirmée ; T25 à rejouer avec l'IA en P5 | `a_documentary_photo_refuses_what_is_forged_and_leaves_by_a_variant`, essai `modes` | - |
| F33 | Panneau de contrôle qualité | P4 | P4 | P5 | T08, T23 | PARTIAL | `panels/guard.tsx`, `crates/core/src/review.rs` : raisons, mesures et limites, accepter ou refuser ; l'endroit le plus touché n'est pas montré | `a_photo_can_be_erased_while_a_result_waits`, essai `modes` | - |
| F34 | Outils composition : orientation, recadrage, redressement, ratio social, grille | P3 | P3 | P3 | T05 | PARTIAL | `crates/image_core/src/geometry.rs`, `panels/crop.tsx` : quarts de tour, miroir, redressement avec grille, lignes qui penchent, proportions, alerte si le cadre coupe une tête | `crop_is_exact_and_a_tilted_frame_never_shows_an_empty_corner`, `a_square_stays_a_square_wherever_it_is`, essai `cadre` | - |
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
| H4 | Jeu de portraits variés, autorisés par écrit | P4 | **en attente : bloque la preuve de la protection** |
| H5 | Fichiers RAW des appareils réellement utilisés | P3 | en attente |
| H7 | Extensions Windows HEIF (gratuite) et HEVC (environ 1 €), si les photos d'iPhone comptent | P3 | en attente |
| H8 | Accord pour créer un compte Windows d'essai, et couper Internet quelques minutes | diffusion hors de cet ordinateur | en attente |
| H6 | Clé et budget d'un fournisseur cloud, si souhaité | P8 | facultatif |
