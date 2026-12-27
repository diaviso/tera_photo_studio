# Journal des changements

## Version 0.9.1 — en essai (26 décembre 2026)
Décision : [ADR-26](ADR/ADR-26-photos-iphone.md).

- Photos HEIC des iPhone : lues par l'application elle-même, sans rien installer ni acheter. Huit sens, couleurs Display P3, 8 et 10 bits. Une photo transparente ou HDR est refusée avec sa raison. Une vraie photo d'iPhone reste à essayer.
- Dossier à remettre : une page « Conditions » à lire avant d'installer.

## Version 0.9 — en essai (26 décembre 2026)
Ce qui protège quand quelque chose tourne mal. Décisions : [ADR-22](ADR/ADR-22-version-candidate-0.9.md).

- Remettre une sauvegarde depuis l'application. Le catalogue remplacé est gardé ; aucune photo n'est touchée. Si le catalogue ne s'ouvre plus, la dernière sauvegarde lisible est proposée au démarrage.
- Mises à jour signées, avec retour à la version précédente. Fermées tant que la clé de l'éditeur n'existe pas.
- Un texte de diagnostic à relire, puis à donner à la personne qui aide : ni photo, ni nom, ni chemin, ni clé.
- Réglages : taille du texte, raccourcis d'une seule touche, carte graphique, mémoire du moteur.
- Clavier et lecteur d'écran : le clavier ne se perd plus après un travail, une boîte ou un changement d'écran ; les photos de la bibliothèque se lisent d'une phrase.
- Aide : une rubrique par écran.
- Désinstallation : garder les données, par défaut, ou les effacer, clés des services externes comprises.
- Guides en français et en anglais, dans le dossier `guides/`, et projet de texte de confidentialité.
- Avec l'installateur : la liste de tous les composants livrés (CycloneDX) et un manifeste avec leurs empreintes.
- Un dossier à remettre avec l'installateur : une page « Commencer ici », le guide et les limites, à ouvrir dans un navigateur ([ADR-25](ADR/ADR-25-remise-a-une-personne.md)).
- Corrigé en cours d'étape : une sauvegarde demandée au moment de l'ouverture pouvait être effacée pendant son écriture, avec un message d'erreur.

### Variantes, légendes et impression
Décisions : [ADR-24](ADR/ADR-24-variantes-et-impression-0.9.md).

- Garder plusieurs retouches d'une même photo, et donner un nom à une étape de l'historique.
- Choisir ce que l'on colle : lumière, couleur, courbes, détails, effets, cadre, zones ou réparations.
- Composer le nom des fichiers exportés.
- Voir l'endroit où une personne a le plus changé, et colorer une zone de retouche sur la photo.
- Légendes : titre, description, auteur, droits et mots-clés du fichier sont montrés, et suivent la photo à l'export selon vos choix de confidentialité. Les mots-clés deviennent des étiquettes si vous le demandez.
- Vos étoiles partent avec le fichier exporté, là où les autres logiciels de photo les lisent, sauf si vous retirez les informations.
- Épreuve à l'écran, dans l'onglet Exporter : les couleurs qui resteront dans le fichier, celles qui seront perdues, et vos profils ICC d'écran ou d'imprimante. C'est une estimation.
- JPEG et TIFF d'imprimerie (CMJN) : lus quand leur profil de couleur est joint.
- Réduire le moiré de couleur, à zéro par défaut, jamais sur une photo où une personne est protégée.
- Corrigé : à l'export, les photos refusées étaient laissées de côté sans rien dire. Leur nombre, leurs noms et la raison s'affichent maintenant.
- Corrigé : après l'ajout d'une table de couleurs, les autres disparaissaient de la liste jusqu'à la réouverture de l'application.

## Version 0.8 — en essai (26 décembre 2026)
Brancher des services externes, si souhaité. Décisions : [ADR-21](ADR/ADR-21-services-externes-0.8.md).

- L'application est « local uniquement » : rien ne sort tant que cet interrupteur n'est pas coupé.
- Un premier service, fal.ai, peut agrandir une photo sans personne : votre clé gardée par Windows, un budget par mois, un accord pour chaque envoi. Il est écrit d'après sa documentation et n'a pas encore servi avec une vraie clé.
- Un envoi dont on ignore s'il est arrivé n'est jamais répété sans vous.
- Chaque connexion, chaque accord et chaque dépense se relit dans les réglages.
- Extensions `.teraplug` : styles, enchaînements et tables de couleurs, sans aucun programme.
- Serveurs d'outils MCP : ils peuvent suggérer des réglages, jamais les appliquer.
- Vitesse de cet ordinateur, mesurée sur place.

## Version 0.7 — en essai (25 décembre 2026)
Traiter un grand nombre de photos. Décisions : [ADR-23](ADR/ADR-23-lots-0.7.md). Limites : [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md).

- Suspendre et reprendre un travail, un lot ou toute la file. Un lot suspendu le reste après une fermeture.
- Faire passer un lot devant les autres.
- Essayer un enchaînement sur trois photos avant de le lancer : de vrais résultats, aucun fichier écrit.
- Bilan d'un lot : à l'écran, en tableau ou en fichier JSON. Il ne contient aucun dossier.
- Filigrane, texte ou logo, jamais posé sur une personne : il change de coin, ou la photo est refusée avec la raison.
- Formats exacts pour l'impression et les réseaux : couper les bords, ou garder toute la photo avec des bandes.
- Planches-contact : des pages A4 avec le nom de chaque photo.

## Version 0.6 — en essai (25 décembre 2026)
Améliorer avec l'IA sur l'ordinateur, et laisser le logiciel proposer. Elle réunit les étapes 0.5 et 0.6 du plan. Limites : [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md).

### Agrandir avec l'IA
Décisions et mesures : [ADR-19](ADR/ADR-19-agrandissement-0.5.md).

- Un petit modèle gratuit, livré avec l'application, ajoute du détail au décor. Il ne voit jamais une personne protégée : elle garde le résultat classique, au bit près.
- La carte graphique sert si elle donne le même résultat que le processeur ; sinon, le processeur prend le relais.
- Quand l'IA ne peut pas servir, l'écran dit pourquoi avant de lancer. Le rapport dit toujours que du détail a pu être inventé.

### Modèles
Décisions : [ADR-18](ADR/ADR-18-modeles-0.5.md).

- Catalogue de modèles gratuits, signé par l'éditeur, avec leurs licences et leurs crédits. Il reste fermé tant que la clé de signature n'existe pas.
- Installer un modèle : rien ne part sur Internet avant un accord dans une boîte de Windows. Un téléchargement coupé reprend où il s'était arrêté.
- Chaque modèle est vérifié, puis essayé dans le moteur isolé avant de servir. S'il échoue, le précédent reste en place.
- Importer un fichier ONNX : mêmes contrôles, et toujours l'étiquette « Droits incertains ».

### Assistant, styles, séries et enchaînements
Décisions : [ADR-20](ADR/ADR-20-automatisation-0.6.md).

- Assistant : il mesure la photo, dit ce qu'il a mesuré et propose. Rien ne s'applique sans un clic.
- Seize styles originaux, au dosage réglable ; styles personnels, importés et exportés.
- Séries : accorder la lumière et la balance des photos d'un même moment.
- Enchaînements : onze modèles, un éditeur visuel, un essai photo par photo avant de lancer.
- Les fichiers exportés portent 300 points par pouce, pour l'imprimeur.

## Version 0.4 — en essai (25 décembre 2026)
Voir la protection des visages à l'œuvre. Décisions : [ADR-12](ADR/ADR-12-couverture.md) et [ADR-17](ADR/ADR-17-modes-0.4.md).

### Personnes
- À l'import, l'application cherche les personnes sur cet ordinateur, avec trois petits modèles d'IA gratuits, livrés avec elle. Elle repère des têtes ; elle ne reconnaît personne et ne garde aucun visage.
- Tête, cheveux et marge sont protégés ; le reste de la photo s'ouvre à la retouche. Au moindre doute, dès deux personnes, ou si la recherche tombe en panne, toute la photo reste protégée jusqu'à votre réponse.
- Onglet Personnes : zones colorées sur la photo, tête oubliée à entourer, réponse à donner en cas de doute.
- Le cadre prévient quand il coupe une tête.
- Bibliothèque : une vue rassemble les photos sans personne, à confirmer d'un coup.
- Pipette : cliquer sur un gris pour régler la balance des blancs.
- Corrigé : sur une photo tournée ou en miroir, une zone de retouche agissait ailleurs que là où elle était dessinée. Elle reste maintenant attachée à la photo.
- Raison exacte d'une photo refusée, et avertissement pour un TIFF de plusieurs pages.
- Corrigé : quand le moteur photo ne pouvait pas démarrer, l'import disait toutes les photos illisibles. Il s'arrête désormais avec la vraie raison, et l'application répare seule la cause connue.
- Corrigé : certains TIFF courants étaient refusés ; sur un PC neuf, le moteur photo de la 0.3 pouvait ne pas démarrer, faute d'une bibliothèque de Microsoft.

### Modes, contrôle et provenance
Décisions et mesures : [ADR-17](ADR/ADR-17-modes-0.4.md). Limites : [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md).

- Choisir la protection de chaque photo : Strict au départ, Pro ou Documentaire. Baisser la protection demande un accord dans une boîte de Windows ; la renforcer ramène la retouche aux nouvelles limites et dit ce qui a changé.
- Quand une personne est délimitée, retoucher autour d'elle : en Strict, elle ne reçoit ni zone, ni netteté, ni défloutage, au bit près.
- En Pro, éclaircir légèrement une personne ou lui donner un peu de netteté. L'écart est mesuré ; un résultat trop loin de la photo attend un avis avant de sortir.
- En Documentaire, tout ce qui change le contenu est refusé.
- Savoir ce qui a été fait à chaque résultat : réglages, moteur, mode, contrôle. Ce rapport peut s'écrire à côté de chaque fichier exporté ; il ne dit rien du propriétaire ni des personnes.
- Chaque fichier exporté est relu par un second moteur, qui n'a jamais vu la photo d'origine : ses pixels, mais aussi son format, son orientation, son profil de couleur et l'absence de position GPS.
- Corrigé en cours d'étape : un export pouvait finir « terminé » sans aucun fichier si le moteur photo tombait en panne ; le bord d'une personne pouvait recevoir un peu de la retouche du décor à l'agrandissement.

## Version 0.3 — en essai (25 décembre 2026)
Retoucher sérieusement une photo, RAW compris. Décisions : [ADR-16](ADR/ADR-16-retouche-0.3.md). Limites : [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md).

- Retoucher : lumière, couleur, courbes, huit couleurs réglables une par une, couleur des ombres et des lumières, noir et blanc, netteté, bruit, voile, vignette, grain. L'original ne change jamais.
- Voir chaque réglage pendant que l'on bouge le curseur : l'image est allégée le temps du geste, puis redevient complète.
- Juger : avant et après, volet, côte à côte, répartition des tons, zones brûlées ou bouchées montrées sur la photo.
- Revenir en arrière : Ctrl+Z, Ctrl+Y et un historique qui garde chaque étape, même après la fermeture.
- Cadrer : proportions, redressement, quarts de tour, miroir, lignes qui penchent. Le cadre ne montre jamais de coin vide.
- Retoucher une partie de la photo avec un dégradé, un ovale ou un pinceau, si l'on a dit qu'elle ne montre personne.
- Limites de prudence : l'application ne sait pas encore trouver un visage. Tant que l'on n'a pas dit qu'il n'y a personne, lumière et couleur restent modérées ; netteté, défloutage, contraste local, voile, grain et zones sont fermés.
- Appliquer une table de couleurs `.cube`, avec une force réglable ; l'écran prévient si elle change nettement la peau.
- Copier les réglages d'une photo et les coller sur d'autres.
- Ouvrir les RAW des appareils reconnus, les TIFF 8 et 16 bits et les WebP.
- Exporter une photo sans l'agrandir, seule ou par sélection ; en TIFF ou en WebP sans perte ; en Adobe RGB ou ProPhoto.
- Contrôler avant l'export : toute la retouche est recalculée et comparée, puis le fichier est relu.
- Un catalogue plus ancien s'ouvre directement ; une copie en est faite avant.
- Pas encore là : les photos HEIC des iPhone.
- Corrigé en cours d'étape : l'aperçu était lent sur une grande photo ; une retouche pouvait rester sans être enregistrée si le bouton de la souris était relâché hors de la fenêtre.

## Version 0.2 — en essai (0.2.0-essai.1, 25 décembre 2026)
Gérer une vraie photothèque. Décisions : [ADR-15](ADR/ADR-15-phototheque-0.2.md). Limites : [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md).

- Trier : étoiles, « retenue » ou « écartée », notes, étiquettes, au clavier ou à la souris, une photo ou une sélection.
- Ranger : projets, albums, glisser-déposer, albums dynamiques qui se remplissent seuls, arborescence des dossiers d'origine.
- Retrouver : recherche sans se soucier des accents, filtres combinés, tri, grille ou liste, trois tailles de vignettes.
- Repérer, sans IA et sans rien effacer : photos peut-être floues, trop sombres ou trop claires, copies exactes, photos ressemblantes, rafales ; comparaison de quatre photos côte à côte.
- Retirer une photo de la bibliothèque, la remettre, ou effacer sa fiche ; le fichier d'origine n'est jamais touché. Annuler avec Ctrl+Z.
- Retrouver les originaux déplacés, par leur contenu et jamais par leur seul nom.
- Sauvegarder le catalogue chaque jour d'utilisation, avant chaque mise à jour et à la demande ; vérifier une sauvegarde.
- Régler : affichage, bibliothèque, place et dossier des images de travail, export habituel, sauvegardes. Chaque section se remet seule à ses valeurs d'origine.
- Accueil en quatre pages, aide, liste des raccourcis, recherche d'une action avec Ctrl+K.
- Un catalogue de la version 0.1 s'ouvre directement ; une copie en est faite avant.
- Corrigé en cours d'étape : le nombre de rafales dépendait de l'ordre d'import ; le clavier ne répondait plus après un retrait ; une sauvegarde remise en place revenait sans ses vignettes.

## Version 0.1 — 24 décembre 2026
Première version installable, non signée. Limites : [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md).

- Importer des JPEG et des PNG, un par un, par dossier ou en les déposant. Les originaux restent à leur place et ne sont jamais modifiés.
- Agrandir de 2 à 8 fois, par grand côté ou dans un cadre, une photo ou un lot, sans IA. Chaque pixel est recalculé et comparé avant l'export.
- Comparer : volet, côte à côte, original, résultat, zoom jusqu'aux pixels, fond noir, gris ou blanc.
- Exporter en JPEG ou PNG, avec les couleurs et les informations choisies. La position GPS est retirée par défaut. Un fichier existant n'est jamais remplacé.
- Annuler, relancer, reprendre un lot après une coupure.
- Interface en français et en anglais, sombre et claire, animations réductibles.
- Interface redessinée à la demande du titulaire : une couleur par action, avancement réel visible partout, transitions entre écrans (doc 02).
- Corrigé en cours d'étape : l'application pouvait rester en mémoire sans fenêtre après sa fermeture ; le composant d'affichage de Microsoft se connectait de lui-même à Internet (ADR-14).
- Corrigé en cours d'étape : un arrêt brutal pouvait laisser un moteur photo en pause ; des démarrages simultanés pouvaient échouer (ADR-14).

## Fin de P0 — 24 décembre 2026
- Contrats de la version 0.1 : source unique en Rust, schémas et types TypeScript générés (ADR-13). 21 commandes, 9 événements, protocole des workers, workflows, presets, manifestes de modèles.
- 64 images de test calculées, avec empreinte et comportement attendu.
- `scripts/setup.ps1`, `generate.ps1` et `check.ps1` ; contrôle rapide avant chaque enregistrement Git.
- Défauts du kit corrigés en écrivant les contrats : noms d'événements refusés par Tauri, masque sans origine, branchements sans destination, réglages de rendu manquants, référence de protection contournable.
- Reliquats de P0 rattachés à la phase qu'ils bloquent (doc 16).

## Essais P0 — 24 décembre 2026
Expériences E1 à E8 exécutées sur la machine de référence. Détail dans chaque ADR, code jetable dans `tools/essais_p0/`.

- Aperçu transmis par la mémoire partagée de WebView2 : 28 à 30 ms au lieu de 143 à 155 ms (ADR-01).
- Un seul moteur d'inférence, avec DirectML comme étage immédiat ; CUDA séparé abandonné (ADR-05).
- Isolation des workers prouvée, GPU compris (ADR-04).
- Dosage de départ de l'IA autour des visages porté à 0,7, avec réduction automatique (ADR-06).
- Modèles gratuits : inclus, installés en un clic ou importés (ADR-11).
- RAW : refus explicite des appareils absents de la liste de LibRaw (ADR-03).
- Non réglé : droits du modèle d'agrandissement, HEIC, WebP, AMD, avis de trois personnes sur le raccord.

## v1.1 documentaire — 24 décembre 2026
Révision avant codage. La version d'origine est conservée dans `archives/kit_v1.0_origine_2026-12-24.zip`.

### Changements de fond
- Moteur image et workers en Rust ; Python réservé au développement (ADR-01).
- Deux moteurs d'inférence au lieu de six : processeur et Windows ML (ADR-05).
- Raccord entre visage protégé et fond amélioré : dosage, transition, grain (ADR-06).
- **Mode Strict précisé :** un débruitage classique léger, identique sur toute l'image, est désormais permis, visages compris. L'IA y reste interdite.
- **Mode Documentaire resserré :** toute IA y est interdite, y compris hors des visages.
- États de couverture et confirmation groupée : un lot se termine sans intervention (ADR-12).
- Un contrôle par fichier exporté, au lieu d'un seul par image.
- Une version installable par phase ; périmètre 1.0 inchangé (ADR-10).
- Stratégie de droits des modèles, avec solution de secours (ADR-11).
- HEIC lu par le codec de Windows (ADR-03).

### Corrections
- Phases : installation, sauvegarde, planche-contact et contrôle d'export étaient exigés avant d'exister ; T24 n'était rattaché à aucune phase avant la recette.
- « Génératif » reçoit une définition vérifiable ; nouvelle matrice opération × mode × zone (doc 19).
- Le contrôle final est placé à un seul endroit : `export_guard`, dans le cœur Rust.
- `/4KUpgrade` et ses variantes ne réduisent plus les photos déjà grandes.
- Exemples JSON du preset et du workflow rendus conformes à leurs propres règles.
- MCP : version 2026-07-28 au lieu de 2025-06-18.
- Contrats et base de données complétés : couverture, cohortes, profils couleur, coûts, provenance, installations, serveurs MCP.

### Ajouts
Tests I13 à I15 et T32 à T35, expériences E1 à E8, registre de suivi, guide du titulaire, douze ADR.
