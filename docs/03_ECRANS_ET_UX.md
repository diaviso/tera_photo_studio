# 03 — Écrans et parcours UX

## Routes
`/welcome` au premier démarrage, `/library`, `/projects/:id`, `/studio/:assetId`, `/compare/:assetId`, `/review/:jobId`, `/batch/new`, `/batch/:id`, `/coverage/:batchId`, `/workflows`, `/workflows/:id`, `/presets`, `/models`, `/integrations`, `/extensions`, `/export/:id`, `/history`, `/settings/:section`, `/help`. Routes internes, pas de HTTP public. Accès direct restauré sans perdre travail. En cas de paramètre invalide : état erreur + retour.

### Bienvenue / configuration
1. « Créer un projet » ou « Importer des photos ». Détecter disque, GPU, runtime, RAM en arrière-plan. Choisir français/anglais, thème.
2. Localisation catalogue/cache, estimateur espace ; jamais scanner disque entier sans sélection.
3. Mode recommandé Strict et local. Modèles optionnels avec taille, licence, débit ; passer sans téléchargement possible et retouche classique utilisable.
4. Résumé matériel et profils proposés. Dernier projet + raccourcis visibles au prochain démarrage.
Critère : aucun compte, aucun réseau requis ; aucun téléchargement caché.

### Bibliothèque / projets
Topbar projet, import, recherche, filtres, bascule grid/liste, compteur sélection. Rail collections : toutes, nouvelles, à revoir, prêtes, rejetées, doublons proposés ; collections manuelles/dynamiques. Centre : tuiles virtualisées, EXIF résumé, rating, état jobs ; panneau métadonnées, tags, dimensions, source manquante, versions. Actions : comparer, éditer, auto, lot, synchroniser, ajouter collection, retirer. Arborescence dossiers reflète uniquement les sources référencées. Tri date/nom/note/qualité/format/appareil. Doublons exacts et perceptuels distingués, aucune fusion automatique. Relocalisation et mise à jour de référence après confirmation hash. Import en arrière-plan, progression, pause, rapport des erreurs.

### Studio — mode Simple
Au premier plan : grande photo, aperçu A/B, quatre contrôles essentiels « Lumière », « Couleur », « Détail », « Résolution » ; bouton « Analyser » -> diagnostics, recommandations modifiables, mode identité visible en permanence. État avant import : importer. Assistants : Amélioration naturelle, reportage, drone, archive, studio. Après analyse, présenter actions et niveau d'intervention, pas d'application irréversible. Choisir résultat, inspecter visage à 100 %, exporter.
### Studio — mode Expert
Toolbar : retour bibliothèque, variantes, A/B, crop/redresser, masque/pinceau, auto, zoom, export. Inspecteur sections : Histogramme/clipping, optique et RAW, exposure, WB, tone curve, color mixer, color grading, détails, upscale, masques, identité, provenance. Chaque section reset, copier sélectivement, entrer valeurs, avant/après section. Filmstrip sélection multi. Historique versions en panneau. Preview résolution adaptée à la fenêtre ; indication « Aperçu »/« Rendu 1:1 » ; rendu 1:1 tuilé si grande image.
### Studio livré en 0.3
Un seul Studio, le même en mode Simple et en mode Expert. La photo occupe l'écran, les autres photos sont en bande dessous, et les outils à droite tiennent en **six onglets** :

| Onglet | Ce qu'il contient |
|---|---|
| Retoucher | protection des visages, répartition des tons, lumière, couleur, courbes, mélangeur de huit couleurs, couleur des ombres et des lumières, noir et blanc, table de couleurs, netteté et bruit, effets, historique |
| Cadrer | proportions et sens, redressement, quarts de tour, miroir, lignes qui penchent ; le cadre se tire à la souris ou se déplace avec les flèches |
| Zones | dégradé, ovale ou pinceau ; sept réglages par zone, seize zones au plus |
| Agrandir | multiplier, grand côté ou cadre ; résultats et leur contrôle |
| Exporter | la photo à sa taille ou un résultat ; format, qualité, profondeur, couleurs, informations, nom déjà pris, dossier |
| Photo | étoiles, choix, fiche de la photo |

- **Protection** : un curseur s'arrête à sa borne ; un réglage fermé porte un bouclier et dit pourquoi. « Il n'y a personne sur cette photo » ouvre tout ; « Remettre la protection » revient en arrière.
- **Enregistrement** : automatique, une étape par geste. Annuler, rétablir, copier, coller et revenir à la photo d'origine restent sous les trois premiers onglets. L'historique garde toutes les étapes.
- **Avant et après** : volet, côte à côte, ou la touche `P`. Un résultat calculé avant la dernière retouche le dit.
- **Pas encore là** : « Analyser » et les assistants (P6), copie d'une seule partie des réglages.

### Ajouté au Studio en 0.4
Un septième onglet, **Personnes**, entre Zones et Agrandir. Dans une petite fenêtre, seul l'onglet ouvert garde son mot.

- **Ce que l'application a vu**, en une phrase : personnes repérées, un doute et ses raisons, aucune personne repérée, recherche en cours. Les zones protégées sont colorées sur la photo.
- **Répondre** : entourer une tête oubliée, à la souris ou au clavier ; confirmer que les zones couvrent tout le monde ; dire qu'il n'y a personne ; revenir à l'avis de l'application.
- **Mode de protection** de la photo : Strict, Pro ou Documentaire. Baisser la protection passe par une question de Windows, où la touche Entrée garde la protection.
- **Résultat à vérifier** (onglets Agrandir et Exporter, écran Travaux) : raisons, trois mesures montrées par rapport à leur limite, accepter ou refuser. « Ce qui a été fait » déplie la provenance.
- **Cadrer** prévient quand le bord coupe ou frôle une tête.
- **Bibliothèque** : la vue « Sans personne » rassemble les photos où rien n'a été vu, pour les confirmer d'un coup.

### Revue identité / qualité
Afficher résultat candidat, original, masks source/output alignés, visage par visage avec identifiant local temporaire (Visage 1, 2...), paramètres appliqués et raisons si ambigu. Boutons « conserver original de la zone », « recommencer conservateur », « ajuster masque », « rejeter », « valider » uniquement si politique le permet. Si Strict échoue à validation automatique, pas de bouton outrepasser. Une image traitée en « protection complète » n'arrive pas ici : elle est valide et porte la mention « Traité en classique : protection complète », avec un lien « Confirmer les zones pour utiliser l'IA ». L'utilisateur peut basculer mode par choix explicite, créer une nouvelle révision et refaire calcul. Mode documentaire n'autorise pas la bascule. Indiquer synthèse et limites. Masques invisibles sur export final.

### Comparateur
Ouvrir source vs révision A/B ou 2 variantes ; split vertical/horizontal, côte à côte, loupe, delta visuelle optionnelle correctement normalisée, fond neutre et zoom synchronisé. Si différentes dimensions, comparer à même champ normalisé, ou 1:1 distinct explicite ; aucun « gain » artificiel via zoom. Afficher infos dimensions/rendu/moteur, pas de score qualité à valeur marketing. Sélection de meilleur résultat crée nouvelle branche de recipe, pas overwrite.

### Lots
Assistant en étapes sur page : sélection → diagnostic → confirmation groupée des photos sans personne détectée (facultative, page dédiée) → recette + stratégie → sample → coût/stockage + consentements → lancer. Choisir profils adaptatifs ou réglages identiques, exclure images, mode Strict figé, destination et versions. Sample par scène/qualité (minimum sélection réelle), comparaison et validation. Queue : fichiers, priorité, étape, temps, erreurs, consommation réelle, interventions. Pause après point sûr, annuler, relancer échecs, déplacer priorité, exporter rapport. Espace « en revue » séparé, pas d'export pour candidats invalides. Alertes discrètes si espace faible/connexion perdue.

### Workflows
Galerie de recettes et éditeur DAG : palette des nœuds, canvas/pan/zoom, inspecteur des paramètres, port typé, minimap utile seulement grands graphes, liste accessible alternative. Boutons simuler, valider, versionner, dupliquer, exporter. Dry-run indique ressources, chemins, étapes cloud et risques, sans réseau. Branches conditionnelles limitées. Preview sur un asset. Erreurs indiquent nœud et solution. Slash commands recherchables : elles ouvrent une recette validée, pas une exécution aveugle.

### Presets / color lab
Filtres type (naturel, reportage, studio, drone, archive, créatif), provenance et compatibilité. Preview avant/après sur photo sélectionnée, intensité réglable, contrôles sous-jacents lisibles, favoris, importer JSON ou .cube dans limite. Import licence/metadata ; profil constructeur calibré seulement si fourni avec droits. Profils créatifs nommés sans affiliation. Sync sélective, sauvegarde utilisateur.

### Modèles
Onglets installés/catalogue/historique ; filtre fonction/runtime/mode autorisé, taille réelle, espace, provenance SHA-256, licence code et poids, état ready/blocked/testing. Détails benchmark, capabilities, installation/reprise/pause, supprimer seulement sans job actif. Approbation avant gros download ; hors ligne : cache catalogue daté et import local vérifié. Ne pas proposer code arbitraire.
### Intégrations / extensions
Fournisseurs, clé masquée et test (réseau explicite), prix estimé si vérifié, capabilities, quota, limite budgétaire, révoquer. Extensions : liste, permission par outil, provenance, exécutions, disable. MCP : ajouter configuration validée, découvrir outils sans donner de photos, approbation par appel ; serveur local non isolable refusé. Aucun bouton connect sans intégration réelle.

### Export
Profils et multi-sorties, destination choisie, résolution, ratio, format, ICC, qualité, profondeur, DPI indicatif pour impression, compression, metadata, filigrane optionnel (refusé sur une zone protégée, autre position proposée), nom template, collisions. Chaque sortie affiche son propre verdict de contrôle. Preview noms/taille estimée, contrôle provenance et liste erreurs. Lancer/cancel, ouvrir dossier sur action utilisateur, rapport. Mode « web » purge GPS par défaut, « archive » conserve selon consentement. Source interdite comme sortie.

### Paramètres (aucune section oubliée)
| Section | Contrôles réels |
|---|---|
| Général | langue, thème auto clair/sombre, réduction motion, densité, démarrage, dialogue intro |
| Bibliothèque | chemins catalogue/cache, import récursif, doublons, thumbnails, favoris, relocalisation |
| Qualité | preview, format intermédiaire, profils ICC, réglages auto, limites de dimension |
| IdentityLock | mode défaut Strict, mode documentaire verrou, visualiser zones, revues ; pas de seuil arbitraire affaiblissant Strict |
| Ressources | carte graphique ou processeur seul, mémoire du moteur, espace ; fils de calcul, simultanéité et batterie réglés par l'application ([ADR-22](../ADR/ADR-22-version-candidate-0.9.md)) |
| Export | presets défaut, destination, naming, metadata GPS, ICC, collisions |
| Modèles | sources approuvées, quotas cache, pack, mises à jour manuelles |
| Cloud | réseau local-only, consentement, clé, budget, coûts, révoquer |
| Extensions | autorisations, activation, désinstallation, journaux |
| Confidentialité | aucune télémétrie par défaut, logs, purge, export données, fichier de diagnostic expurgé |
| Sauvegardes | fréquence locale, destination, vérification avec simulation, remise en place |
| Accessibilité | clavier, raccourcis d'une touche, taille du texte, contrastes, lecteur d'écran, animations réduites ; répartie entre Affichage et Clavier |
| Mises à jour | version, canal stable, vérification consentie, notes, rollback |
| À propos | versions, licences, matériel, aide, contact configuré sans lien inventé |

## Scénarios d'acceptation UX
A. Nouveau utilisateur offline : import JPEG -> auto fidèle -> comparer -> export. B. RAW pro : ajuster WB/curves/masque, synchroniser cohortes -> TIFF 16 bit. C. Lot 500 : diagnostiquer -> sample -> reprendre après crash -> rapport. D. Portrait faible : lock Strict + review -> conservateur ou rejet. E. Fournisseur cloud : clé valide -> prix/plafond -> consentement -> traitement -> annuler et vérifier facturation. F. Installer modèle : catalogue -> licence -> consentement -> hash -> self-test -> traitement réel. G. Clavier et 200 % DPI : toutes les actions essentielles utilisables. Chaque route : loading, vide, résultat, erreur, permission refusée, hors ligne.
