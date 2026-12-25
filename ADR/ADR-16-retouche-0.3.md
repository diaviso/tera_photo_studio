# ADR-16 — Version 0.3 : retouche, recadrage, RAW, nouveaux formats
**Statut :** DÉCIDÉE · prouvée en partie le 25-12-2026

## Contexte
La version 0.3 doit permettre de retoucher sérieusement une photo, y compris un RAW, sans jamais abîmer l'original ni sortir de la promesse IdentityLock. Les visages ne sont pas encore détectés : cela vient en 0.4.

## Décisions

### 1. Une retouche est une recette, pas une image
Le catalogue garde la liste des réglages. L'image finale est refaite à partir de l'original, à la demande. Chaque enregistrement qui change un réglage crée une étape. Revenir à une étape en ajoute une nouvelle ; aucune n'est effacée. Un résultat déjà préparé garde le numéro de sa recette ; si la recette change, l'écran le signale : « Avant la dernière retouche ».

### 2. Le cœur corrige la recette, l'écran ne fait que la montrer
Toute recette, d'où qu'elle vienne, passe par les bornes du [doc 19](../docs/19_MATRICE_OPERATIONS.md). Un réglage trop fort est ramené à la borne. La vérification (`recipe.validate`) rend la liste de ce qui a été ramené ; l'enregistrement rend la recette telle qu'elle est gardée. Une recette qui ne respecte plus les bornes du jour n'est ni préparée ni exportée. Un réglage ajouté plus tard sans borne fait échouer les essais.

### 3. Sans détection, toute photo est protégée
Tant que l'utilisateur n'a pas dit qu'il n'y a personne, les bornes Strict s'appliquent à toute l'image. Netteté, défloutage, contraste local, voile, grain et zones sont fermés. S'il choisit « Il n'y a personne sur cette photo », les domaines complets s'ouvrent. S'il se ravise, la recette est ramenée dans les bornes par une nouvelle étape. C'est une déclaration de l'utilisateur, notée comme telle avec sa date.

### 4. Bornes précisées
Le doc 19 ne disait pas tout. Ces règles y sont maintenant :

| Réglage | Borne Strict | Raison |
|---|---|---|
| Teinte (vert – magenta) | ± 30 | agit sur le teint comme la température |
| Température d'une photo déjà développée | − 32 à + 51 | c'est ± 1500 K autour de la lumière du jour, sur l'échelle de ce curseur |
| Température d'un RAW | ± 1500 K autour de la lumière notée par l'appareil, entre 2000 et 15 000 K | même écart, autour de la vraie lumière ; si l'appareil n'a rien noté, le curseur des photos développées sert à sa place |
| Courbes | écart de 0,15 au plus avec la droite | même effet qu'un contraste ou qu'une exposition |
| Exposition automatique | partage les 2 EV de l'exposition | les deux s'ajoutent |
| Perspective | ramenée à 3 % d'étirement | le doc 19 la refusait ; elle suit la même règle que les autres |

### 5. Le contrôle refait tout le calcul
L'image préparée est recalculée en entier par le cœur, à partir de l'original décodé, et comparée valeur par valeur. La moindre différence la rend inutilisable. Le fichier exporté est ensuite relu : un PNG, un TIFF ou un WebP doit être identique à ce qui était attendu ; un JPEG perd toujours un peu, son écart est mesuré et limité. Ces contrôles prouvent que l'image est bien la recette appliquée à l'original. Ils ne jugent pas si la retouche est belle.

### 6. Cadrage en une seule fois
Quart de tour, redressement, miroir, perspective et cadre sont réunis en une seule transformation : le cadrage ne rééchantillonne l'image qu'une fois. Sans redressement ni perspective, les pixels sont simplement recopiés. Agrandir ou réduire reste un second calcul. Le cadre ne montre jamais de coin vide : il est rétréci puis rapproché de la demande. La taille est arrondie avant la position ; un carré reste donc un carré au pixel près.

### 7. RAW : LibRaw à part, licence CDDL-1.0
LibRaw est offert sous deux licences au choix. **CDDL-1.0** est retenue : elle permet de livrer la DLL sans la modifier, à condition de joindre la licence et d'indiquer où trouver le code. `scripts/build.ps1` les met dans l'installateur. La DLL est chargée seulement dans le moteur isolé, sans accès au réseau ni aux dossiers de l'utilisateur, et seulement si son empreinte est celle de la construction. Sans elle, l'application marche et dit que les RAW ne sont pas lus. Un appareil absent de la liste de LibRaw est refusé, sauf pour un DNG. Un capteur à quatre couleurs est refusé aussi.

Le développement part de la balance des blancs notée par l'appareil. Il ne reprend ni sa courbe ni son style : l'image peut paraître plus neutre que le JPEG du même appareil.

### 8. Formats
Lecture : JPEG, PNG, TIFF 8 et 16 bits, WebP, RAW. Écriture : JPEG, PNG, TIFF, WebP. Le WebP est écrit sans perte, en 8 bits. ProPhoto impose 16 bits, donc PNG ou TIFF. Un WebP animé, un TIFF à plans séparés ou aux couleurs rares (CMJN, palette) est refusé ; le message dit seulement que le format n'est pas pris en charge, sans la raison exacte. D'un TIFF de plusieurs pages, seule la première est lue.

### 9. Une photo s'exporte sans être agrandie
L'export prépare d'abord l'image à sa taille, retouches comprises, avec le même contrôle. Dans le Studio, une préparation déjà faite pour la même recette sert de nouveau. Depuis la bibliothèque, chaque export prépare les photos.

### 10. L'aperçu applique la même recette à une photo réduite
La photo est réduite de moitié en moitié, une fois ; la recette s'applique ensuite, avec le même code, à la réduction juste au-dessus de la taille de l'écran. En vue réduite, les défauts d'un pixel et les carrés du JPEG n'existent plus : ces réglages n'y sont pas calculés. Netteté, bruit et flou se jugent à 100 %.

Pendant un geste, la fenêtre demande une image allégée : un pixel par point de page, soit 2,25 fois moins sur un écran réglé à 150 %, et 800 000 au plus. L'image complète est demandée 0,16 seconde après le dernier changement, puis la remplace. C'est le repli prévu pour l'expérience E2 dans le [plan](../docs/16_PLAN_IMPLEMENTATION.md). L'écran ne signale pas cette courte attente.

## Conséquences
- La recette ouvre la voie aux modèles de réglages (P6) et au traitement par lots (P7).
- La 0.4 remplacera la déclaration « personne » par une détection, avec confirmation.

## Preuve attendue
T03, T04, T05, T11, T30 et T35 ; aperçu sous 150 ms au 95ᵉ centile sur une photo de 24 mégapixels ; export identique dans les quatre formats ; vrais RAW de plusieurs marques.

## Preuve obtenue le 25-12-2026
- Essais automatiques, tous bons : calcul d'image 39, cœur 18, application 10, photothèque 9, retouche 5, contrats 13, contrôle d'export 2, moteur photo 12, formats 4, RAW 4, liaison LibRaw 3, interface 13.
- 13 vrais fichiers RAW : 10 lus, 3 refusés comme prévu, car leurs appareils manquent à la liste de LibRaw 0.22.2 ([ADR-03](ADR-03-formats.md)).
- Dans la vraie fenêtre, tous bons :
  - `retouche` : réglages, annulation et reprise, contraste ramené à sa borne, réglages copiés sur une autre photo, réglage trop fort réduit au collage et nommé à l'écran, tout retrouvé après fermeture, export en JPEG, PNG, TIFF et WebP qui montrent la même photo ;
  - `cadre` : quart de tour, cadre tiré à la souris, carré exact de 916 × 916 après redressement ;
  - `zones` : fermées tant qu'une personne peut être là, puis dégradé et pinceau, puis fermées de nouveau ;
  - `brut` : un RAW de Nikon D2Xs éclairci puis exporté en TIFF 16 bits de 4312 × 2868 ;
  - `ancien-0.2` : un catalogue fait par la 0.2 installée (88 photos, 2 albums, 1 projet, 1 étiquette) ouvert par la 0.3, 339 lignes comparées une à une, aucune perte ;
  - `grand` : 10 000 photos ouvertes en 1,5 seconde, retenues puis annulées d'un coup ;
  - les six onglets du Studio à quatre tailles de fenêtre et à 200 %, en français et en anglais : aucun texte ne déborde.
- Calcul seul de l'aperçu complet, photo de 24 millions de pixels, fenêtre de 1512 × 1008 : exposition 38 ms, ombres 57 ms, saturation 62 ms ; tous les réglages avec débruitage : 253 ms.

### Vitesse de l'aperçu pendant un geste (T35)
Du mouvement du curseur à la photo redessinée. Photo de 24 mégapixels, fenêtre de 1440 × 900 sur un écran réglé à 150 %, 25 mouvements par curseur, image allégée.

| Curseur | Médiane | 95 % des images | Pire image | Images par seconde |
|---|---|---|---|---|
| Exposition | 42 ms | 57 ms ou moins | 149 ms | 19,7 |
| Ombres | 54 ms | 97 ms ou moins | 158 ms | 16,7 |
| Saturation | 77 ms | 106 ms ou moins | 143 ms | 13,3 |

L'objectif, 150 ms pour 95 % des images, est tenu ; une image des ombres l'a dépassé. Mesuré sur un seul ordinateur, rapide (24 fils) : un ordinateur plus modeste sera plus lent. Le temps de l'image complète, après le geste, n'a pas été mesuré dans la fenêtre.

## Reste à prouver
- T35 sur un ordinateur modeste, et avec tous les réglages à la fois : là, le calcul complet dépasse déjà l'objectif.
- HEIC, CR3 et RAF d'appareils reconnus : voir l'[ADR-03](ADR-03-formats.md).

## Retour arrière
Chaque réglage est un module. Un format ou un réglage dont la preuve échoue est fermé et affiché comme tel. Une version 0.2 refuse le catalogue de la 0.3 et ne l'abîme pas ; la copie faite avant la migration se remet en place à la main.
