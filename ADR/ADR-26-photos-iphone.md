# ADR-26 — Lire les photos HEIC des iPhone
**Statut :** DÉCIDÉE · 26-12-2026 · écrite ; la lecture d'une vraie photo reste à prouver

## Contexte
L'ami à qui l'application est destinée travaille avec des photos d'iPhone. Elles sont en HEIC : un fichier au format HEIF dont les images sont comprimées en HEVC. Le HEVC est couvert par des brevets, donc l'[ADR-03](ADR-03-formats.md) interdit d'en livrer un décodeur.

## Décisions

### 1. Windows lit les pixels
L'application se sert de deux extensions du Microsoft Store : « HEIF Image Extension », gratuite, et « HEVC Video Extensions », à environ 1 €. Celui qui utilise l'application les installe lui-même. Elle ne les achète pas, ne les installe pas et n'ouvre pas le magasin à sa place.

### 2. Notre code lit tout le reste
La taille, le sens, le profil de couleur, la date et la légende sont lus par `crates/heif`, en Rust, sans rien demander à Windows. Chaque longueur est vérifiée. Pour les pixels, seul le lecteur HEIF de Microsoft est appelé, par son identifiant.

### 3. C'est nous qui redressons
La documentation de Microsoft ne dit pas si Windows redresse la photo. L'application lui donne donc une copie en mémoire où le sens est neutralisé, puis applique elle-même le sens du fichier. Si la taille rendue n'est pas celle attendue, la photo est refusée. Le sens répété dans l'EXIF est ignoré, comme le veut la norme.

### 4. Tout se passe dans le moteur isolé
Un fichier piégé n'atteint ni vos dossiers ni Internet. L'original n'est jamais modifié.

### 5. Un manque est nommé
À l'import et dans les réglages, l'application dit laquelle des extensions manque, ou les deux d'un coup, ou s'il manque le pack multimédia des Windows « N ».

### 6. Refusés, avec un message
Une image transparente, un recadrage caché dans le fichier et des couleurs HDR : les lire donnerait une image fausse. L'AVIF reste refusé.

## Ce qui n'est pas repris
- La carte de lumière HDR des iPhone et la carte de profondeur du mode Portrait : la photo ordinaire est lue, sans elles.
- La courte vidéo d'une Live Photo, qui est un autre fichier.
- L'écriture en HEIC.

## Preuves au 26-12-2026
| Point | Résultat |
|---|---|
| Structure : 8 sens, mosaïque, profil Display P3, 10 bits | exacte sur des fichiers calculés, relus aussi par libheif |
| Fichier coupé à chaque octet, ou un octet changé partout | aucun arrêt du moteur |
| Extension absente | nommée juste, avec la même raison dans le moteur isolé et les réglages |
| Extension du Microsoft Store vue depuis le moteur isolé | oui, constaté avec l'extension AV1 |
| Pixels, sens et couleurs d'un HEIC lu par Windows | **BLOCKED** : cet ordinateur n'a pas les deux extensions |
| Vraie photo d'iPhone | **BLOCKED** : même raison |

Les essais `workers/image_worker/tests/heic.rs` et `an_iphone_photo_opens_or_the_import_says_what_to_install` contrôlent les pixels d'eux-mêmes dès que les extensions sont là.

## Retour arrière
Retirer `heic`, `heif` et `hif` de la liste des fichiers ouverts : ils sont de nouveau refusés avec un message. Rien d'autre n'en dépend.
