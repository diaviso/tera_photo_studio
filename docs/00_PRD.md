# 00 — PRD fonctionnel officiel

## Positionnement et objectif
**TeraPhoto Studio** est un laboratoire photo desktop local-first pour photographes, communicants, institutions, journalistes, studios, créateurs et équipes médias. Il transforme une sélection d'images en résultats homogènes, contrôlés et exportables sans imposer de cloud. Le produit doit être facile pour le débutant et profond pour l'expert. La qualité se mesure, ne se déduit pas de la résolution.

### Profils et usages
- Débutant : déposer des photos, voir le diagnostic, choisir « Améliorer naturellement », valider aperçu, exporter.
- Photographe : RAW, étalonnage, filmstrip, masques, synchronisation sélective, pipeline 16 bits, export de séries.
- Communication : 500 photos d'un événement, tri, exposition homogène, visage intact, JPEG web + archive TIFF, métadonnées.
- Restaurateur : comparer plusieurs moteurs, traiter des zones, consentement aux reconstructions, enregistrer provenance.
- Expert technique : installer des modèles vérifiés, sélectionner GPU, construire workflows, mesurer qualité et coût.
- Administrateur local : stockage, diagnostics, politique cloud, clés, mises à jour et sauvegardes. Aucun compte serveur requis.

## Périmètre exigé et critères
Tous les IDs ci-dessous doivent figurer dans le registre et être liés aux tests. Un moteur tiers dépendant d'un poids non approuvé reste indisponible avec motif réel ; la fonction de base doit disposer d'une voie locale autorisée. Les profils stylistiques sont originaux et testés. Une fonction peut être livrée par étapes (doc 16) ; le critère ci-dessous vaut pour la 1.0.

| ID | Fonction attendue | Critère d'acceptation |
|---|---|---|
| F01 | Bienvenue, tutoriel court, choix stockage, détection GPU/RAM/disque | Démarrer hors ligne, sans compte, importer en deux actions ; diagnostic réel |
| F02 | Import dossiers/fichiers, glisser-déposer, import récursif contrôlé | RAW/JPEG/PNG/TIFF/WebP reconnus, HEIC si Windows sait le lire, sinon explication et marche à suivre ; doublons signalés |
| F03 | Photothèque, projets/collections, filtres, recherche, notes, étoiles, flags | Pagination/virtualisation, sélection multiple, recherche et métadonnées persistantes |
| F04 | Tri intelligent : doublons, flou, exposition, scènes proches | Suggestions locales réversibles, aucun effacement automatique |
| F05 | Développement RAW/dématriçage et métadonnées EXIF/IPTC/XMP | Original immuable, profil colorimétrique et orientation corrects |
| F06 | Retouche manuelle globale : lumière, contraste, WB, couleur, courbes, HSL, détail, vignette/grain, perspective | Contrôles numériques, undo/redo, neutre = absence d'altération |
| F07 | Masques manuels, sujet/portrait/ciel (si moteur), zones, pinceau, feather, exclusion | Masques éditables, aperçu overlay, politique visage inspectable |
| F08 | Upscale ×2/×3/×4/×8, long côté 2K/4K/8K/16K, dimensions libres, modes fit/fill/pad | Pixels exacts indiqués, aspect conservé en fit, pas de crop implicite, jamais de réduction implicite d'une image déjà plus grande que la cible |
| F09 | Denoise chroma/luma, deblur modéré, netteté, deblock, anti-halo, moiré/CA et hot pixels | Procédés documentés, pas de correction magique ; si non pris en charge, explication |
| F10 | IdentityLock Strict / Pro / Restauration, multi-visages, contrôle local | Strict ne transmet pas la zone protégée à une IA ; repli sûr en classique complet ; aucun effet de collage visible entre visage et fond |
| F11 | Portraits (texture, lumière, tonalité), peau naturellement préservée | Désactivé par défaut dans Strict pour retouches locales faciales ; Pro sous limites ; pas de géométrie modifiée |
| F12 | Restauration archives, poussières/rayures, taches, recolorisation optionnelle | Séparation restauration réelle vs synthèse ; comparaison obligatoire |
| F13 | Détourage, nettoyage, inpainting, remplacement fond | Intervention explicite par masque ; interdiction d'altérer zone protégée |
| F14 | Étalonnage pro : LUT, profils, courbes, split tone, histogramme, gamut et soft proof estimatif | ICC cohérents, LUT 3D importée et validée, aucun faux profil constructeur |
| F15 | Comparateur A/B, split, côte à côte, clignotement manuel, zoom verrouillé, loupe 1:1, cartes masque | Cursors et zoom synchronisés, choix version, comparaison pixel et couleur cohérente |
| F16 | Presets originaux, catalogue, favoris, import/export JSON, LUT compatibles | Versionnés, réglables, appliqués non destructivement ; aucun preset ne désactive IdentityLock |
| F17 | Assistant automatique : diagnostic, suggestions, niveau d'intervention, scores explicables | Montre étapes et raisons, confidence réelle ou « inconnue », aperçu obligatoire avant exécution coûteuse |
| F18 | Traitement par lots, file, prévisualisation échantillon, réglages adaptatifs, exclusions | 500 photos sans intervention obligatoire (ADR-12) ; pause, reprise, annulation, retry, rapport individuel et pas de double export |
| F19 | Éditeur visuel de workflows DAG, recettes, branchement suivant diagnostic | Cycles refusés, contrat de ports, version figée, simulation sans réseau, prévision coût |
| F20 | Gestionnaire de modèles locaux : liste, installer, désinstaller, validation, test, versions | Installation atomique et hash/licence vérifiés, retour arrière, moteurs non approuvés bloqués |
| F21 | Fournisseurs cloud BYOK, estimation, santé, limites, test de clé et consentement | Local par défaut ; coût/quotas et limites connus, pas de upload automatique |
| F22 | Plugins déclaratifs, MCP optionnels, import de workflow | Autorisations minimales, sandbox effective ou refus ; toute action sensible confirmée |
| F23 | Export multi-profils JPEG/PNG/TIFF/WebP, profondeur/qualité/ICC/EXIF, nommage | Écrire fichier temp puis publier ; préserver source, gérer collisions et disque plein |
| F24 | Historique non destructif, variantes, snapshots, copie sélective | Reproductibilité : recette + versions + asset ; revert sans perte |
| F25 | Paramètres complets : interface, cache, mémoire, GPU, stockage, confidentialité, clavier, extensions, diagnostics | Chaque réglage persiste, reset granulaire, tests d'effet réel |
| F26 | Sauvegarde/restauration catalogue + recettes, relocalisation sources | Backup cohérent, manifeste et dry-run avant restauration ; aucune overwrite par défaut |
| F27 | Recherche commandes, aide locale, raccourcis, bascule simple/expert, FR/EN | Navigation clavier, libellés accessibles, guide hors ligne, changement de langue |
| F28 | Installation Windows, MAJ signées, désinstallation et export diagnostics | Test machine propre et compte standard ; échec update = ancienne version exploitable |
| F29 | Provenance export : dimensions, opérations, moteur/version, mode identité et synthèse | Rapport JSON facultatif côté export sans biométrie ; UI indique reconstruit vs fidélité |
| F30 | Benchmark local, facturation usage (sans vente imposée), journal de jobs | Vitesse mesurée par moteur/hardware et coûts estimé/réel distincts ; pas de coût inventé |
| F31 | Fonction « Rendu appareil » et rendu series | Profils créatifs indépendants ; calibration par chart possible ; pas de prétention capteur simulé fidèle |
| F32 | Mode documentaire/institutionnel | Strict seul, protection renforcée, altération sémantique interdite, audit des corrections et export |
| F33 | Panneau de contrôle qualité | Détection problèmes et passage en revue ; original/résultat, raisons, rejet, retry conservateur |
| F34 | Outils composition : orientation, recadrage, redressement, ratio social, grille | Preview exact, métadonnées et cadrage cohérents ; alerte si sujet coupé |
| F35 | Export presse & réseaux, nommage, planches-contact d'aperçus | Préconfiguration modifiable ; planche lisible produite localement, fichier contrôlé |

## Critères de valeur
- Parcours simple : importer, auto, comparer, exporter ; une action de retour claire.
- Parcours expert : chaque paramètre est transparent, versionné, modifiable, répétable.
- Travail offline : import, preview, bibliothèque, retouche classique, file et export sans Internet. Les modèles déjà installés et testés sont disponibles offline.
- Sécurité : aucun fichier original modifié ; aucun transfert cloud en l'absence de consentement ; aucune exposition de secrets.
- Qualité : pas de dégradation silencieuse ni d'apparence plastique imposée ; mesure à la fois fidélité, netteté, artefacts et revue humaine.
- UI : pas de navigation modale ; pas de page vide factice ; état d'erreur, vide, attente, succès pour chaque vue.

## Hors promesse
Pas de création de détails véridiques à partir d'informations absentes. Pas de copie pixel pour pixel d'interface propriétaire, de presets ATN ou LUT commerciales sans droits, de simuler exactement un capteur ou une optique, d'identifier une personne. Pas de restauration forensique certifiée ni de garantie numérique universelle. Les GPU/NPU et formats réellement supportés dépendent des tests, codecs et droits. Pas de fonctions vidéo, mobile ou SaaS imposées.
