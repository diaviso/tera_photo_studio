# ADR-16 — Version 0.3 : retouche, recadrage, RAW, nouveaux formats
**Statut :** DÉCIDÉE · 25-12-2026

## Contexte
La version 0.3 doit permettre de retoucher sérieusement une photo, y compris un RAW, sans jamais abîmer l'original ni sortir de la promesse IdentityLock. Les visages ne sont pas encore détectés : cela vient en 0.4.

## Décisions

### 1. Une retouche est une recette, pas une image
Le catalogue garde la liste des réglages. L'image finale est refaite à partir de l'original, à la demande. Chaque enregistrement crée une étape. Revenir à une étape n'efface pas les suivantes. Un résultat déjà agrandi garde le numéro de sa recette ; si la recette change, l'écran le signale : « Avant la dernière retouche ».

### 2. Le cœur corrige la recette, l'écran ne fait que la montrer
Toute recette, d'où qu'elle vienne, passe par les bornes du [doc 19](../docs/19_MATRICE_OPERATIONS.md). Un réglage trop fort est ramené à la borne et la liste des changements est rendue. Un réglage ajouté plus tard sans borne fait échouer les essais.

### 3. Sans détection, toute photo est protégée
Tant que rien ne prouve l'absence de personne, les bornes Strict s'appliquent à toute l'image. Netteté, défloutage, contraste local, voile, grain et zones sont fermés. L'utilisateur peut dire « Il n'y a personne sur cette photo » ; les domaines complets s'ouvrent. S'il se ravise, la recette est ramenée dans les bornes. C'est une déclaration de l'utilisateur, notée comme telle.

### 4. Bornes précisées
Le doc 19 ne donnait pas de valeur pour quatre cas :

| Réglage | Borne Strict | Raison |
|---|---|---|
| Teinte (vert – magenta) | ± 30 | agit sur le teint comme la température |
| Température d'une photo déjà développée | − 32 à + 51 | c'est ± 1500 K autour de la lumière du jour, sur l'échelle de ce curseur |
| Courbes | écart de 0,15 au plus avec la droite | même effet qu'un contraste ou qu'une exposition |
| Exposition automatique | partage les 2 EV de l'exposition | les deux s'ajoutent |

### 5. Le contrôle refait tout le calcul
Avant l'export, l'image retouchée est recalculée en entier et comparée. La moindre différence bloque la publication. Ce contrôle prouve que l'image est bien la recette appliquée à l'original. Il ne juge pas si la retouche est belle.

### 6. Géométrie en une seule fois
Quart de tour, redressement, miroir, perspective et cadre sont réunis en une seule transformation. L'image n'est donc rééchantillonnée qu'une fois. Le cadre ne montre jamais de coin vide : il est rétréci puis rapproché de la demande. La taille est arrondie avant la position ; un carré reste donc un carré au pixel près.

### 7. RAW : LibRaw à part, licence CDDL-1.0
LibRaw est offert sous deux licences au choix. **CDDL-1.0** est retenue : elle permet de livrer la DLL sans la modifier, à condition de citer la licence et l'adresse du code. La DLL est chargée seulement dans le moteur isolé, sans accès au réseau ni aux dossiers, et seulement si son empreinte est celle de la construction. Sans elle, l'application marche et dit que les RAW ne sont pas lus. Un appareil absent de la liste de LibRaw est refusé, sauf pour un DNG.

### 8. Formats
Lecture : JPEG, PNG, TIFF 8 et 16 bits, WebP, RAW. Écriture : JPEG, PNG, TIFF, WebP. Le WebP est écrit sans perte. ProPhoto impose 16 bits, donc PNG ou TIFF. Un WebP animé, un TIFF à plans séparés ou aux couleurs rares (CMJN, palette) est refusé avec une raison.

### 9. Une photo s'exporte sans être agrandie
L'export prépare d'abord l'image à sa taille, retouches comprises, avec le même contrôle. Une préparation déjà faite pour la même recette sert de nouveau.

## Conséquences
- La recette ouvre la voie aux modèles de réglages (P6) et au traitement par lots (P7).
- La 0.4 remplacera la déclaration « personne » par une détection, avec confirmation.

## Preuve attendue
T03, T04, T05, T11, T30 et T35 ; aperçu sous 150 ms au 95ᵉ centile sur une photo de 24 mégapixels ; export identique dans les quatre formats ; vrais RAW de plusieurs marques.

## Retour arrière
Chaque réglage est un module. Un format ou un réglage dont la preuve échoue est fermé et affiché comme tel.
