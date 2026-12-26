# Guide du titulaire

Ce guide explique le projet sans jargon. Vous n'avez pas besoin de lire le reste pour le piloter.

## Le produit en une phrase
Un logiciel Windows qui améliore vos photos, une par une ou par centaines, sans changer le visage des gens.

## Comment le projet avance
Dix étapes suivent une phase d'essais. Chacune, de la première à la neuvième, vous donne une version à installer et à essayer.

| Version | Ce que vous pourrez faire |
|---|---|
| Essais (P0) | Je vérifie que les idées les plus risquées fonctionnent. Une petite application d'essai est installée sur votre ordinateur, pour juger la vitesse. |
| 0.1 | Importer une photo, l'agrandir, comparer avant/après, exporter |
| 0.2 | Ranger et retrouver toutes vos photos |
| 0.3 | Retoucher lumière, couleurs et détails, y compris les fichiers RAW |
| 0.4 | Voir la protection des visages à l'œuvre |
| 0.5 | Utiliser l'IA, sur votre ordinateur |
| 0.6 | Recevoir des suggestions et appliquer des styles |
| 0.7 | Traiter 500 photos d'un coup |
| 0.8 | Brancher des services en ligne, si vous le voulez |
| 0.9 | Tester la version presque finale |
| 1.0 | Remettre le logiciel à votre ami, une fois essayé chez lui |

## Les décisions déjà prises
| Décision | Pourquoi |
|---|---|
| Le moteur photo est écrit en Rust plutôt qu'en Python | Dix fois plus rapide dans l'essai fait sur votre ordinateur : les curseurs devraient réagir immédiatement |
| L'IA utilise des modèles gratuits, installés dans l'application | Pas d'abonnement, pas d'Internet nécessaire, comme VoiceStudio |
| L'IA ne touche jamais aux visages en mode normal | C'est la promesse du produit |
| Le fond est amélioré avec retenue autour des visages | Sinon le visage paraîtrait flou devant un décor trop net |
| En cas de doute, la photo est traitée sans IA | Un lot de 500 photos se termine sans que vous validiez chaque image |
| Une version installable à chaque étape | Vous jugez sur pièces au lieu d'attendre la fin |
| Le cloud arrive en dernier | Le logiciel doit être complet sans Internet et sans abonnement |

Les explications détaillées sont dans le dossier [ADR](ADR/README.md).

## À qui va l'application
Vous l'offrez à un ami, qui s'en servira dans son travail. Il n'y a donc ni certificat à acheter, ni clé à créer ([ADR-25](ADR/ADR-25-remise-a-une-personne.md)). Le dossier à lui remettre se prépare avec `tools/python/handover.py`.

## Ce que j'attends de vous
| Quoi | Quand | Pourquoi |
|---|---|---|
| Lire et accepter la licence gratuite de Visual Studio Community, de Microsoft | Avant de remettre l'application | L'installateur contient de petits fichiers de Microsoft : cette licence permet de les joindre |
| Une vingtaine de photos avec des personnes : portraits, groupes, nuit | Phase d'essais | Vérifier que le visage et le décor vont bien ensemble |
| Des portraits variés : teints clairs et foncés, tresses, barbes, lunettes, tous âges | Dès que possible | Sans eux, la protection des visages ne peut pas être validée honnêtement |
| Quelques fichiers RAW de vos appareils | Dès que possible | Vérifier qu'ils sont bien lus : j'en ai essayé dix modèles avec succès, mais trois appareils très récents sont refusés |
| Deux ou trois photos d'un iPhone, en HEIC, dont une prise debout | Avant de remettre l'application, ou chez votre ami | L'application les lit sans rien acheter, mais je n'ai pu l'essayer que sur des images fabriquées |
| Votre accord pour joindre le lecteur HEIC à l'application | Avant de la remettre | Il est gratuit et libre, mais le format est couvert par des brevets. Pour une copie offerte, le risque est faible, pas nul ([ADR-26](ADR/ADR-26-photos-iphone.md)) |

Pour toute photo de personne, il faut un accord écrit, donné par un parent pour un enfant. Les photos restent sur votre ordinateur et n'entrent jamais dans le dépôt de code.

## Ce que les essais ont montré (24 et 25 décembre 2026)
- **La photo suit les curseurs** : elle se redessine en 0,04 à 0,08 seconde en général, sur votre ordinateur. Un ordinateur moins rapide sera plus lent.
- **L'IA est isolée** : elle ne peut ni lire vos originaux, ni aller sur Internet.
- **Votre carte graphique est utilisée** : 10 à 20 fois plus vite que le processeur.
- **Le visage et le décor vont bien ensemble** dans 32 cas sur 34. Votre avis reste à recueillir.
- **Ce qui manque** : un modèle d'agrandissement aux droits clairs, un essai sur de vraies photos HEIC, et les RAW de certains appareils sortis récemment.

## La préparation est terminée
- **Les règles d'échange** entre la fenêtre, le moteur photo et l'IA sont écrites et vérifiées. Une demande anormale est refusée.
- **69 images de test**, toutes fabriquées par calcul, servent à vérifier chaque version.
- **Un contrôle automatique** passe avant chaque enregistrement du travail. Il refuse aussi les mots de passe, les photos et les données personnelles.

## La version 0.9 à essayer
Elle remplace la 0.6 et reprend vos photos, vos albums, vos étoiles et vos retouches. Une copie de votre ancien catalogue est faite avant. Elle réunit les étapes 0.7, 0.8 et 0.9.

1. Lancez l'installateur. Windows affiche « Éditeur inconnu » : c'est normal tant que l'application n'est pas signée.
2. **Un grand lot.** Importez un dossier de cent photos, sélectionnez-les toutes, agrandissez-les. Dans « Travaux », suspendez, fermez l'application, rouvrez-la, reprenez.
3. **Deux versions d'une photo.** Dans le Studio, créez une variante et retouchez-la autrement. La première ne bouge pas.
4. **Coller une partie des réglages.** Copiez une retouche, puis choisissez seulement la lumière, ou seulement les couleurs.
5. **Avant une impression.** Onglet « Exporter », bouton « Épreuve » : l'écran montre les couleurs que le fichier perdrait.
6. **Vos étoiles.** Donnez-en à une photo, exportez-la, puis regardez-la dans l'Explorateur de Windows : elles y sont.
7. **Remettre une sauvegarde.** Réglages, Sauvegardes, « Vérifier », puis « Remettre cette copie ».

L'application reste « local uniquement » : rien ne sort de l'ordinateur tant que vous n'ouvrez pas vous-même un service externe. Le mode d'emploi complet est dans [guides/GUIDE_FR.md](guides/GUIDE_FR.md).

### Ce qu'il faut regarder
- **Le détail ajouté par l'IA.** Il peut inventer une texture qui n'existait pas. Est-il naturel dans le feuillage, les murs, les tissus ?
- **Les têtes oubliées.** Vérifiez les zones colorées dans l'onglet « Personnes ». Regardez surtout les enfants, les coiffures, les voiles, les profils et les personnes de dos. Je ne peux pas le juger à votre place.
- **Les grands lots.** Une photo refusée dit-elle clairement pourquoi ?

### Ce qui attend une décision de votre part
- La clé qui signe les mises à jour et la liste des modèles. Sans elle, les deux restent fermées.
- Un compte et une clé chez un service en ligne, si vous en voulez un. Celui qui est prévu n'a jamais servi pour de vrai.

Ce qui manque est écrit dans les [limites connues](KNOWN_LIMITATIONS.md).

### Vos sauvegardes
L'application copie son catalogue chaque jour où vous l'ouvrez : étoiles, albums, étiquettes, notes et retouches. **Elle ne copie pas vos photos.** Un disque peut tomber en panne sans prévenir : gardez vos photos sur deux disques, et demandez de temps en temps une sauvegarde sur le second (Réglages, Sauvegardes, « Sauvegarder dans un dossier »).

### Remettre une sauvegarde en place
Dans Réglages, Sauvegardes : « Vérifier », lisez ce que la copie contient, puis « Remettre cette copie ». L'application se rouvre avec elle. Le catalogue d'avant est gardé dans la même liste : on peut revenir.

Si l'application ne s'ouvre plus et ne propose pas de copie elle-même, à la main :

1. Dans Réglages, Sauvegardes, cliquez sur « Vérifier » : la sauvegarde doit être saine.
2. Fermez TeraPhoto Studio.
3. Dans l'Explorateur, collez `%LOCALAPPDATA%\TeraPhotoStudio` dans la barre d'adresse.
4. Renommez le dossier `catalog` en `catalog ancien`, puis créez un dossier vide nommé `catalog`.
5. Ouvrez `backups`, puis le dossier de la date voulue. Copiez son fichier `catalog.sqlite` dans le nouveau dossier `catalog`.
6. Ouvrez TeraPhoto Studio. Les vignettes se refont en quelques instants.

Gardez `catalog ancien` tant que vous n'avez pas vérifié que tout est revenu.

## Ce qui pourra coûter de l'argent
- Un certificat de signature, seulement si l'application est un jour vendue ou proposée au public.
- Un service cloud, seulement si vous en voulez un.
- Un avis juridique avant une vente : conseillé.

Rien ne sera acheté ni souscrit sans votre accord.

## Les risques à connaître
1. **Les droits des modèles d'IA.** Gratuit ne veut pas dire « vendable » : certains modèles gratuits interdisent l'usage commercial. Les modèles de protection des visages sont trouvés. Celui d'agrandissement aussi : il est gratuit et sa licence permet la vente.
2. **Le rendu autour des visages.** S'il n'est pas naturel, les photos de personnes seront agrandies sans IA.
3. **L'ampleur.** 35 fonctions, c'est beaucoup. Les étapes permettent de corriger la direction en route.

## Petit lexique
| Mot | Sens |
|---|---|
| IdentityLock | La règle qui interdit de modifier les visages |
| Mode Strict | Le mode normal, le plus protecteur |
| RAW | Le fichier brut d'un appareil photo |
| Lot | Un groupe de photos traitées ensemble |
| Modèle | Un « cerveau » d'IA téléchargeable, spécialisé dans une tâche |
| ADR | Une fiche qui explique une décision technique |
| Gate | Les vérifications à réussir avant l'étape suivante |
