# ADR-15 — Version 0.2 : photothèque, tri, réglages, sauvegardes
**Statut :** DÉCIDÉE · 25-12-2026

## Contexte
La version 0.2 doit gérer une vraie photothèque : projets, albums, recherche, tri, originaux déplacés, sauvegardes, réglages. Le doc 08 donne les tables prévues, mais laisse ouverts plusieurs choix visibles par l'utilisateur.

## Décisions

### 1. Étoiles, choix et note appartiennent à la photo
Le doc 08 les plaçait dans chaque projet. Une même photo aurait alors pu avoir cinq étoiles ici et aucune là, sans que l'écran l'explique. Une photo a donc une seule note, partout. Un projet regroupe des photos ; un album les range. Une photo peut être dans plusieurs projets et plusieurs albums sans être copiée.

### 2. Un album dynamique est une recherche enregistrée
Il garde les critères, pas la liste : une photo y entre ou en sort toute seule.

### 3. Retirer n'efface rien
« Retirer de la bibliothèque » masque la photo ; elle reste dans « Retirées » avec sa note et ses résultats, et se remet d'un clic. Comme il s'annule, le retrait ne demande pas de confirmation. L'effacement définitif du catalogue est une action séparée, confirmée, réservée aux photos déjà retirées. Aucune des deux ne touche au fichier d'origine.

### 4. Tout rangement s'annule
Chaque changement (étoiles, choix, étiquettes, albums, retrait) rend un numéro. Le donner à `library.undo` remet l'état d'avant. Ctrl+Z et le bouton « Annuler » des messages s'en servent. Une annulation ne remplace pas un changement plus récent de la même photo. Cette mémoire dure le temps d'une ouverture.

### 5. Un original déplacé se retrouve par son contenu
L'utilisateur désigne un dossier. L'application vérifie en arrière-plan que les originaux sont toujours là. Seuls les fichiers de la taille exacte cherchée sont lus, et seule une empreinte SHA-256 identique est acceptée. Un nom identique ne suffit jamais.

### 6. Le tri est un calcul, pas une IA
Le moteur isolé mesure à l'import, dans la même lecture que la vignette : netteté, lumière, zones brûlées ou bouchées, empreinte visuelle, couleurs dominantes. Aucune personne n'est cherchée ni reconnue. Les mesures donnent des suggestions : photo peut-être floue, sombre, trop claire, photos très ressemblantes, rafales. Rien n'est rejeté ni effacé tout seul. Les seuils portent un numéro de version : un changement refait l'analyse.

### 7. Copies exactes et photos ressemblantes sont séparées
Même contenu à deux endroits : une seule photo au catalogue, deux emplacements. Photos ressemblantes : empreintes visuelles proches **et** couleurs proches **et** forme semblable. « Ce ne sont pas des doublons » est retenu pour ces photos-là ; une photo nouvelle peut rouvrir la question.

Une rafale réunit des photos du même appareil, prises à moins de trois secondes l'une de l'autre et de couleurs voisines. Beaucoup d'appareils n'écrivent pas les fractions de seconde : le regroupement ne dépend donc pas de l'ordre des photos.

### 8. Les listes se lisent par rang
Le doc 11 prévoyait un curseur. Dans une grille de 10 000 photos, on doit pouvoir sauter au milieu : `asset.list` prend un rang de départ. Les autres listes gardent le curseur.

### 9. L'interface ne reçoit toujours aucun chemin
L'arborescence montre des noms de dossiers et des numéros. Ouvrir l'emplacement d'un original passe par le cœur.

### 10. Réglages dans le catalogue
Ils étaient dans la mémoire de l'affichage, hors de toute sauvegarde. Ils sont dans la table `settings`, une ligne par section, et sont repris de la version 0.1 au premier lancement. Une ligne illisible redonne la valeur d'origine de cette section, sans toucher aux autres.

### 11. Sauvegardes et migrations
- Copie par l'API de sauvegarde de SQLite, contrôlée, puis publiée d'un seul geste. Une copie inachevée est ignorée et effacée au démarrage suivant.
- Une par jour d'utilisation, sauf s'il en existe déjà une ce jour-là, une avant chaque migration, et à la demande, au besoin sur un autre disque. Sept copies automatiques gardées ; les copies demandées ne s'effacent pas seules.
- La migration travaille sur une copie contrôlée avant de prendre la place du catalogue.
- La sauvegarde contient le catalogue, pas les photos ni les vignettes. Au démarrage, une photo mesurée dont la vignette manque est mesurée de nouveau : la grille se remplit seule après une remise en place.
- L'assistant de restauration reste en P9. D'ici là, « Vérifier » dit si une copie est saine et ce qu'elle contient, et le guide explique la remise en place à la main.

### 12. Images de travail
Leur place maximale se règle, leur dossier aussi. Changer de dossier rouvre le cœur dans la même fenêtre. Le dossier doit être sur un disque qui gère les droits (NTFS) : le moteur isolé en dépend.

## Conséquences
- Les commandes ajoutées sont dans le doc 11 et le catalogue des contrats.
- Une photo importée en 0.1 est analysée au premier lancement de la 0.2, si son original est présent.

## Preuve attendue
T02 complet ; T01, T20, T21 et T29 en partie ; coupure forcée pendant une migration et pendant une sauvegarde ; catalogue 0.1 réel ouvert par la 0.2 ; 10 000 photos au catalogue.

## Preuve obtenue le 25-12-2026
- Catalogue laissé par la vraie version 0.1 (30 photos, 30 agrandissements) : ouvert, analysé, sauvegardé avant, rien de perdu.
- Catalogue calculé de 10 003 photos : chaque recherche, tri ou compteur sous 300 ms ; 10 000 photos notées puis remises d'un coup.
- Processus tué pendant la migration et pendant la copie : le catalogue reste toujours lisible et complet.
- Sauvegarde remise en place à la main : photos, étoiles et vignettes revenues.
- Import : environ 45 petites photos par seconde sur le disque système.
- Dans la fenêtre, avec 10 000 photos : ouverture en 0,9 s, recherche en 0,16 à 0,18 s pause de frappe comprise, défilement à 5 ms par image (95e centile : 8 ms), tout choisir en 0,06 s.
- Défaut trouvé par cet essai et corrigé : une touche tapée juste après `Ctrl+A` agissait sur une seule photo.

## Retour arrière
La version 0.1 refuse un catalogue 0.2 et ne l'abîme pas. La copie faite avant la migration se remet en place à la main.
