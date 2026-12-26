# Guide de TeraPhoto Studio

Version 0.9.1. [English version](GUIDE_EN.md).

TeraPhoto Studio trie, retouche et agrandit vos photos sur votre ordinateur. Vos fichiers d'origine ne sont jamais modifiés. Sans votre demande, aucune photo ne quitte l'ordinateur.

Les mots entre guillemets « » sont ceux que vous lirez à l'écran.

## Sommaire

1. [Installer](#1-installer)
2. [Premiers pas](#2-premiers-pas)
3. [Importer et trier](#3-importer-et-trier)
4. [Retoucher](#4-retoucher)
5. [La protection des personnes](#5-la-protection-des-personnes)
6. [Agrandir, avec ou sans IA](#6-agrandir-avec-ou-sans-ia)
7. [Traiter beaucoup de photos](#7-traiter-beaucoup-de-photos)
8. [Exporter et imprimer](#8-exporter-et-imprimer)
9. [Les modèles d'IA](#9-les-modèles-dia)
10. [Services externes et extensions](#10-services-externes-et-extensions)
11. [Stockage et sauvegardes](#11-stockage-et-sauvegardes)
12. [Remettre une sauvegarde, et quand ça ne marche pas](#12-remettre-une-sauvegarde-et-quand-ça-ne-marche-pas)
13. [Réglages et accessibilité](#13-réglages-et-accessibilité)
14. [Clavier](#14-clavier)
15. [Désinstaller](#15-désinstaller)
16. [Limites connues](#16-limites-connues)

## 1. Installer

**Ce qu'il faut.** Un ordinateur sous Windows 11, avec un processeur 64 bits classique (x64). L'application n'a été essayée que sur un seul ordinateur : ailleurs, son comportement n'est pas connu.

1. Double-cliquez sur le fichier d'installation.
2. Windows affiche un avertissement : lisez le paragraphe suivant avant de continuer.
3. Suivez les étapes. Aucun mot de passe d'administrateur n'est demandé : l'application s'installe pour votre compte seulement.

**L'avertissement de Windows.** L'installateur n'est pas encore signé. Une signature permet à Windows de vérifier qui a fabriqué un programme. Sans elle, Windows écrit « Éditeur inconnu » et peut bloquer le lancement par une grande fenêtre bleue. Cet avertissement est justifié : Windows ne peut pas savoir d'où vient le fichier, et ce guide ne peut pas vous le prouver non plus.

- Continuez seulement si vous avez reçu le fichier directement de la personne ou de l'organisation qui le distribue. Dans la fenêtre bleue, le lien « Informations complémentaires » fait apparaître le bouton qui permet d'exécuter le fichier.
- Si le fichier vient d'ailleurs, ou si vous avez un doute, ne l'ouvrez pas.
- Ne coupez jamais votre antivirus pour installer l'application. S'il bloque le fichier, arrêtez-vous et demandez de l'aide.

**Internet.** L'application s'appuie sur WebView2, un composant de Microsoft déjà présent dans Windows 11. S'il manque, l'installateur le télécharge chez Microsoft. L'installation sans Internet n'a pas été essayée.

**Changer de version.** Lancez le nouvel installateur par-dessus l'ancienne version. Votre catalogue, vos réglages et vos retouches restent. L'application ne cherche jamais de mise à jour d'elle-même, et la page « Mises à jour » des réglages est fermée dans cette version.

## 2. Premiers pas

Au premier lancement, quatre pages vous accueillent :

1. « Bienvenue » : la langue et l'apparence.
2. « Ce que l'application promet ».
3. « Votre ordinateur » : ce que l'application a trouvé, et le dossier des images de travail. Choisissez un autre disque si le vôtre est petit.
4. « À vous de jouer » : importez vos premières photos.

« Passer » ferme cette présentation. Pour la revoir : « Aide », puis « Revoir la présentation ».

**Se repérer.** À gauche de la fenêtre :

| Écran | À quoi il sert |
|---|---|
| « Bibliothèque » | voir, trier et retrouver toutes vos photos |
| « Studio » | travailler sur une photo |
| « Automatiser » | appliquer une suite d'étapes à plusieurs photos |
| « Travaux » | suivre ce qui est en cours |
| « Réglages » | adapter l'application |
| « Aide » | lire une réponse courte, sans quitter l'application |

En bas à gauche, l'application dit si elle travaille. Elle indique aussi « Hors ligne, sur ce PC » ou, si vous l'avez décidé, « Services externes permis ».

**Vous cherchez une action ?** Tapez Ctrl+K, ou cliquez sur « Que voulez-vous faire ? ». Écrivez quelques lettres, puis Entrée.

**Un premier essai en cinq minutes**

1. Glissez une photo dans la fenêtre.
2. Ouvrez-la d'un double-clic : elle passe dans le Studio.
3. Dans l'onglet « Retoucher », regardez ce que propose l'« Assistant », puis cliquez sur « Appliquer » si cela vous plaît.
4. Tapez P pour comparer avec la photo d'avant.
5. Dans l'onglet « Exporter », choisissez un dossier, puis cliquez sur « Exporter ». Un nouveau fichier est écrit. L'original n'a pas bougé.

## 3. Importer et trier

### Importer

Glissez des photos ou un dossier dans la fenêtre. Vous pouvez aussi utiliser le bouton « Importer », ou « Importer un dossier ».

- **Formats lus** : JPEG, PNG, TIFF, WebP et les RAW de nombreux appareils.
- **Photos d'iPhone (HEIC)** : Windows doit avoir deux extensions, voir ci-dessous.
- **Formats refusés** : les RAW de quelques appareils très récents. L'application le dit avec un message.
- Vos fichiers restent dans leurs dossiers. L'application garde leur emplacement et une vignette.
- Une photo déjà présente n'est pas ajoutée deux fois.
- Un fichier peut peser 1 Go au plus.

**Pour les photos d'iPhone**, installez depuis le Microsoft Store :

1. « HEIF Image Extension », gratuite ;
2. « HEVC Video Extensions », à environ 1 €.

Importez ensuite de nouveau vos photos. Dans les Réglages, la case « HEIC (iPhone) » dit si tout est là, ou ce qui manque. Sans ces extensions, un iPhone peut aussi donner des JPEG : Réglages de l'iPhone, Appareil photo, Formats, « Le plus compatible ».

L'application mesure ensuite chaque photo et cherche les personnes, sur votre ordinateur. Vous pouvez continuer à travailler pendant ce temps. Si un fichier a été refusé, la raison est dans « Travaux », sous « À noter ».

### Donner son avis

Choisissez une photo, puis tapez :

- 1 à 5 pour les étoiles, 0 pour les enlever ;
- P pour « Retenir », X pour « Écarter », U pour « Sans choix ».

Les flèches passent à la photo suivante. Ctrl+Z annule le dernier rangement, jusqu'à la fermeture de l'application.

Le panneau de droite ajoute des étiquettes, une note, un album ou un projet. Il montre aussi la légende écrite dans le fichier : titre, description, auteur, droits, mots-clés. « Mots-clés en étiquettes » les transforme en étiquettes. La légende elle-même ne se modifie pas ici.

### Ranger et retrouver

La colonne « Rangement », à gauche, contient :

- les vues toutes prêtes : « Toutes les photos », « Dernier import », « Retenues », « Écartées », « À vérifier », « Agrandies ». D'autres apparaissent quand elles servent : « Sans personne », « Introuvables », « Retirées » ;
- « Scènes et doublons » ;
- vos albums, vos étiquettes et les dossiers d'origine.

Un **album** se crée avec « Nouvel album ». Glissez-y des photos. Une photo peut être dans plusieurs albums sans être copiée. Un **projet** réunit les photos d'un même travail : celles que vous importez pendant qu'il est ouvert y entrent.

**Rechercher.** Ctrl+F cherche dans les noms, les dossiers, les étiquettes, les notes et les appareils. « Filtres » ajoute les étoiles, vos choix, le format et les remarques : « Peut-être floue », « Très sombre », « Très claire ». « Enregistrer comme album » garde la recherche : cet album se remplit ensuite tout seul.

### Les photos qui se ressemblent

Sous « Scènes et doublons » :

- « Ressemblantes » : des photos presque pareilles ;
- « Rafales » : des photos prises à moins de trois secondes d'écart ;
- « Copies exactes » : le même fichier à plusieurs endroits ;
- « Scènes » : des photos prises à la suite dans la même lumière ([voir les séries](#les-séries-et-les-scènes)).

« Comparer en grand » affiche deux à quatre photos côte à côte. « Retenir la plus nette » choisit pour vous, d'après la mesure de netteté. « Ce ne sont pas des doublons » défait un groupe.

Ces groupes et ces remarques sont des propositions, parfois fausses. Une photo volontairement floue ou sombre sera signalée à tort. Rien n'est écarté sans vous.

### Retirer une photo

« Retirer de la bibliothèque » enlève la photo de l'écran. Son fichier reste sur le disque. Elle attend dans « Retirées », où vous pouvez la remettre.

« Effacer du catalogue » va plus loin : vos étoiles, vos notes, vos retouches et vos agrandissements de cette photo sont perdus. Le fichier d'origine, lui, reste toujours.

### Un fichier a été déplacé

La photo passe dans « Introuvables ». Cliquez sur « Rechercher les originaux » et désignez le dossier. L'application compare le contenu, pas le nom : une autre photo ne peut pas prendre sa place.

## 4. Retoucher

Ouvrez une photo dans le Studio, onglet « Retoucher ». Chaque réglage s'enregistre tout seul dans le catalogue. Rien n'est écrit dans votre fichier.

- Double-cliquez sur un curseur pour le remettre à zéro.
- Cliquez sur sa valeur pour l'écrire vous-même.
- Au-dessus de la photo, « Comparer » pose une séparation à tirer. « Côte à côte » montre les deux images.
- Jugez la netteté et le bruit en « Taille réelle » (touche 1) : sur la photo réduite, leur effet se voit mal.

### L'assistant

Il mesure la photo et dit ce qu'il a vu : photo sombre, lumière colorée, bruit visible… Il propose un réglage pour chaque point. Rien ne s'applique sans votre clic. « Retirer » enlève une proposition, « Tout appliquer » les prend toutes. Ce sont des estimations : fiez-vous à vos yeux.

### Les styles

Seize styles sont fournis, chacun montré sur votre photo. Cliquez, puis réglez le « Dosage ».

Votre retouche vous plaît ? « Garder ma retouche » en fait un style. Vous pouvez aussi l'enregistrer en fichier pour le donner, ou en recevoir un avec « Importer ».

### Les réglages

| Groupe | Ce qu'il fait |
|---|---|
| « Lumière » | exposition, contraste, hautes lumières, ombres, blancs, noirs |
| « Couleur » | température, teinte, vivacité des couleurs. La pipette « Choisir un gris dans la photo » corrige une photo trop jaune ou trop bleue |
| « Courbes » | réglage fin de la lumière et de chaque couleur |
| « Mélangeur de couleurs » | agir sur une seule famille de couleurs |
| « Couleur des ombres et des lumières » | teinter le sombre et le clair séparément |
| « Noir et blanc » | passer en noir et blanc, et doser chaque couleur |
| « Table de couleurs » | appliquer un fichier .cube |
| « Netteté et bruit » | netteté, bruit, taches de couleur, moiré, carrés du JPEG, léger flou, franges |
| « Effets » | contraste local, voile, bords plus sombres, grain de film |

« Réduire un léger flou » ne sauve pas une photo bougée ou mal mise au point.

### Cadrer

L'onglet « Cadrer » coupe, redresse, tourne et retourne la photo. « Lignes qui penchent » corrige un bâtiment qui semble tomber. L'application prévient si le bord du cadre coupe une tête. « Revenir au cadre d'origine » annule tout le cadrage.

### Les zones

L'onglet « Zones » retouche une partie de la photo. Choisissez « Dégradé », « Ovale », « Pinceau », « Couleurs proches » ou « Ciel », puis réglez les curseurs de la zone.

- « Voir la zone » la montre en couleur. Vérifiez toujours : le ciel est trouvé par calcul.
- « Agir partout ailleurs » inverse la zone.
- « Remplacer la zone » la rend transparente ou la remplit d'une couleur. La transparence reste en PNG, TIFF et WebP, pas en JPEG.

Cet onglet est fermé tant que toute la photo est protégée ([voir la protection](#5-la-protection-des-personnes)).

### Réparer

L'onglet « Réparer » cache une poussière, un fil ou une rayure. Peignez sur le défaut : un morceau voisin le couvre. « Raccorder » fond les couleurs, « Copier » les garde telles quelles.

L'application cherche seule l'endroit à copier. Pour le choisir vous-même, utilisez « Choisir l'endroit à copier », ou Alt+clic. Une personne protégée ne peut pas être réparée.

### Les variantes

Une variante est une deuxième retouche de la même photo, sans copier le fichier. Dans « Variantes », cliquez sur « Nouvelle variante » : elle part de ce que vous voyez, puis suit son chemin. L'export et les lots prennent la variante ouverte. Deux variantes ne se comparent pas côte à côte.

### L'historique

« Historique » garde chaque étape. Cliquez sur l'une d'elles pour y revenir : les suivantes ne sont pas effacées. Le crayon donne un nom à une étape importante. « Revenir à la photo d'origine » enlève toute la retouche.

### Donner la même retouche à d'autres photos

« Copier les réglages », ouvrez une autre photo, puis « Coller les réglages ». Vous choisissez les groupes à coller. Chaque groupe est collé en entier, et la copie s'oublie à la fermeture.

## 5. La protection des personnes

L'application cherche les personnes et protège leur tête : le visage, les cheveux et une marge autour. Cette protection est active d'office sur chaque photo. Les mains et le corps n'en font pas partie.

L'onglet « Personnes » dit ce qui a été trouvé et montre les zones protégées en couleur. **Regardez-les.** Vérifiez surtout les enfants, les coiffures, les voiles, les profils et les personnes de dos.

### Répondre à l'application

| Vous voyez | Ce que vous pouvez faire |
|---|---|
| Une tête a été oubliée | « Ajouter une tête », puis entourez-la sur la photo |
| Toutes les têtes sont couvertes | « Ces zones couvrent tout le monde » |
| Il n'y a vraiment personne | « Il n'y a personne sur cette photo » : toute protection est levée |
| Vous vous êtes trompé | « Revenir à l'avis de l'application » |

**Toute la photo reste protégée** quand l'application a un doute, quand elle n'a trouvé personne, et dès que deux personnes sont présentes. Cela dure jusqu'à votre réponse. Pendant ce temps, les réglages ont des limites plus serrées, l'IA n'est pas utilisée, et les onglets « Zones » et « Réparer » peuvent être fermés.

Pour répondre sur plusieurs photos à la fois, ouvrez la vue « Sans personne » de la bibliothèque. Parcourez-la bien avant de cliquer sur « Il n'y a personne sur ces photos ».

### Les trois modes

Le mode se choisit photo par photo.

| Mode | Ce qui peut changer |
|---|---|
| « Strict » | sur les personnes, seules la lumière et les couleurs, dans des limites. C'est le mode de départ, et celui que nous conseillons |
| « Pro » | le bruit et la netteté peuvent aussi toucher les personnes, un peu. Le résultat est mesuré ; s'il s'écarte trop, l'application vous demande votre avis |
| « Documentaire » | cadrage, lumière et couleurs de toute la photo seulement. Ni zone, ni IA, ni envoi à un service |

Quitter « Strict » pour un mode moins protecteur demande votre accord dans une boîte de Windows. Quand un avis est demandé, comparez avec la photo en taille réelle, puis choisissez « Accepter ce résultat » ou « Le refuser ».

### Ce que l'application garantit

- Les zones protégées suivent les règles du mode choisi. Un style, un enchaînement, un modèle d'IA ou une extension ne peut pas les contourner.
- Chaque résultat est contrôlé avant l'export. S'il ne respecte pas les règles, il est refusé.
- L'IA n'ajoute pas de détail sur une personne protégée.
- Personne n'est reconnu. L'application repère où est une tête, jamais de qui il s'agit.

### Ce qu'elle ne garantit pas

- **Trouver tout le monde.** Une tête oubliée et non ajoutée n'est pas protégée.
- **Un visage inchangé au pixel près.** La lumière et les couleurs peuvent bouger, dans des limites. Un agrandissement calcule de nouveaux pixels partout. Un fichier JPEG modifie très légèrement toute l'image ; le PNG, le TIFF et le WebP évitent ce dernier point.
- **Juger à votre place.** Les limites ont été réglées par calcul, pas sur de vrais visages.

## 6. Agrandir, avec ou sans IA

Ouvrez l'onglet « Agrandir » et choisissez la taille :

- « Multiplier » : 2, 3, 4 ou 8 fois ;
- « Grand côté » : 4K, 8K, 16K, ou un nombre de pixels ;
- « Cadre » : une largeur et une hauteur à ne pas dépasser.

L'écran annonce la taille finale, la taille d'impression à 300 points par pouce et la durée estimée. Cliquez ensuite sur « Agrandir ».

4K, 8K et 16K sont des dimensions. Une petite photo portée à 8K a plus de pixels, mais ne montre pas ce que l'appareil n'a pas vu. Un résultat ne peut pas dépasser 250 millions de pixels.

### Sans IA

C'est la méthode de départ. L'image devient plus grande et aucun détail n'est inventé. Une photo douce reste douce.

### Avec l'IA

Activez « Ajouter du détail avec l'IA ». Tout se passe sur votre ordinateur, sans Internet. « Force du détail » dose l'effet.

- **Ce détail est estimé.** Il n'était pas dans la photo et peut être faux. Comparez en taille réelle avant de garder le résultat.
- L'IA ne touche jamais aux personnes protégées. Si l'application n'est pas sûre de les avoir toutes trouvées, elle travaille sans IA et le dit. Confirmez les zones dans l'onglet « Personnes » pour l'autoriser.
- Sur un JPEG très compressé, l'IA peut accentuer les défauts.
- Si le calcul échoue, essayez « Sans la carte graphique » : c'est plus lent, mais parfois plus sûr.

La qualité de cette fonction a été mesurée sur des images fabriquées par calcul, pas encore jugée sur de vraies photos.

### Le résultat

Il apparaît dans « Résultats », avec l'avis du contrôle : « Contrôle réussi », « À vérifier » ou « Résultat refusé ». « Ce qui a été fait » détaille chaque opération. « Exporter ce résultat » en fait un fichier.

« Avant la dernière retouche » signale un résultat dépassé : vous avez changé la photo depuis. Relancez l'agrandissement.

## 7. Traiter beaucoup de photos

### Les lots, depuis la bibliothèque

Choisissez plusieurs photos : Ctrl+A les prend toutes, Maj et les flèches étendent le choix. Des onglets apparaissent à droite.

- « Retoucher » : partez de l'assistant, d'un style ou d'une photo modèle. Tout s'annule en une fois.
- « Agrandir » : la même taille pour toutes.
- « Exporter » : les mêmes choix de fichier pour toutes.
- « Planche » : voir la [planche-contact](#la-planche-contact).

Chaque photo garde sa propre protection. Les photos en mode « Documentaire » ne reçoivent pas la retouche commune.

### Les enchaînements

Un enchaînement est une suite d'étapes : mesurer, corriger, agrandir, contrôler, écrire. L'écran « Automatiser » en propose onze, par exemple « Passer en 4K », « Photo ancienne » ou « Prêt pour l'impression ».

1. Choisissez vos photos dans la bibliothèque.
2. Dans « Automatiser », cliquez sur un enchaînement. L'application montre ce que chaque étape fera, sans rien lancer.
3. Cliquez sur « Essayer sur trois photos » : vous voyez de vrais résultats, sans fichier écrit dans vos dossiers.
4. Choisissez le dossier d'arrivée.
5. Cliquez sur « Lancer sur n photos » (n est le nombre de photos choisies).

Pour composer le vôtre, cliquez sur « Modifier une copie ». Les étapes se relient toutes seules, et l'écran dit ce qui reste à corriger. Un enchaînement peut se donner en fichier, et s'importer.

### Les séries et les scènes

Dans la bibliothèque, « Scènes » réunit les photos prises à la suite, par le même appareil et dans la même lumière. L'étoile marque la référence.

1. Retouchez la photo de référence.
2. Revenez à la scène et cliquez sur « Accorder sur la référence ».
3. Les autres photos suivent, chacune avec sa propre correction de lumière et de couleur.

« Mettre à part » et « Réunir avec la suivante » corrigent les groupes. « Prendre comme référence » change la photo de référence. Une photo sans date de prise de vue n'entre dans aucune scène.

### Suivre les travaux

L'écran « Travaux » permet de suspendre, reprendre, faire passer devant ou annuler. Un lot suspendu termine d'abord la photo en cours.

Fermer l'application n'annule rien : les travaux reprennent à la prochaine ouverture. Un lot que vous aviez suspendu reste suspendu. « Voir le bilan » résume un lot terminé et s'enregistre en tableau. « Relancer » reprend ce qui a échoué.

## 8. Exporter et imprimer

L'export écrit toujours un **nouveau** fichier. Un fichier existant n'est jamais remplacé. Choisissez le dossier, puis cliquez sur « Exporter ».

### Choisir le format

| Format | Pour quoi faire |
|---|---|
| JPEG | envoyer, publier, faire tirer. Léger. La qualité se règle de 60 à 100 |
| PNG | garder l'image sans perte. S'ouvre partout, plus lourd |
| TIFF | un imprimeur ou un autre logiciel de retouche |
| WebP | le web, sans perte, plus léger que le PNG |

Pour les « Couleurs », gardez sRGB si vous hésitez. Display P3, Adobe RGB et ProPhoto RGB servent à des usages précis. « Profondeur » : 16 bits pour retoucher ailleurs, 8 bits sinon.

### Choisir la taille

- « Entière » : la taille de la photo retouchée.
- « Écran » : un grand côté en pixels. La photo est seulement réduite.
- « Tirage » : une largeur et une hauteur en millimètres. 300 points par pouce convient à un tirage regardé de près.

Si la photo n'a pas la même forme que le papier, choisissez : « Entière » (tout est visible, un côté plus court), « Remplir » (les bords qui dépassent sont coupés), ou des marges blanches ou noires.

L'application n'imprime pas elle-même. Donnez le fichier à votre imprimeur ou à votre logiciel d'impression.

### L'épreuve à l'écran

Dans l'onglet « Exporter » du Studio, « Voir les couleurs du fichier » montre les couleurs qui resteront. « Signaler les couleurs perdues » les peint en magenta, à l'écran seulement.

« Ajouter un profil » reçoit le profil ICC donné par un imprimeur. Il sert à l'épreuve, pas au fichier exporté. L'épreuve est une estimation : seul un tirage d'essai fait foi.

### Légendes et informations

| Choix | Ce que contient le fichier |
|---|---|
| « Conserver, sans la position GPS » | les informations de prise de vue et la légende, sans le lieu. C'est le choix de départ |
| « Tout retirer » | ni informations de prise de vue, ni légende, ni étoiles |
| « Tout conserver, position GPS comprise » | tout, y compris l'endroit exact |

La légende comprend le titre, la description, l'auteur, les droits et les mots-clés. Attention : le nom d'une personne écrit dans une légende ou dans le nom du fichier suit la photo.

« Joindre un rapport de provenance » ajoute un petit fichier qui dit ce qui a été fait. Il informe, mais ne prouve rien : il n'est pas signé.

### Nom des fichiers et filigrane

« Nom des fichiers » assemble le nom de la photo, un numéro, la largeur ou la hauteur. Ce modèle s'oublie à la fermeture.

« Filigrane » pose un texte ou un logo sur les copies. Il n'est jamais posé sur une personne protégée. Si les personnes d'une photo ne sont pas délimitées, il ne peut aller que dans une marge blanche ou noire.

### La planche-contact

Choisissez plusieurs photos dans la bibliothèque, puis « Planche ». Vous obtenez des pages A4 en JPEG, avec 12, 20, 35 ou 48 photos par page. « Écrire le nom des fichiers » ajoute les noms.

## 9. Les modèles d'IA

Un modèle est un fichier qui sait faire une tâche. L'application en contient déjà pour deux usages : ajouter du détail en agrandissant, et trouver les personnes pour les protéger. Ils sont gratuits et fonctionnent sans Internet.

Dans « Réglages », « Modèles d'IA » :

- « Ajoutés par vous » : « Importer un fichier… » accepte un modèle d'agrandissement au format ONNX, en un seul fichier de 512 Mo au plus. Il est vérifié, puis essayé à part, avant de pouvoir servir. Vérifiez vous-même que vous avez le droit de l'utiliser.
- « À télécharger » : aucun téléchargement n'est ouvert dans cette version.
- « Vitesse de cet ordinateur » : « Mesurer » donne le temps réel de chaque calcul chez vous.

## 10. Services externes et extensions

**Tout est fermé d'office.** L'application marche entièrement sans service externe. Vous pouvez ignorer ce chapitre.

### Ouvrir un service

Dans « Réglages », « Services externes », l'interrupteur « Ne joindre aucun service externe » est actif. Le couper demande votre accord dans une boîte de Windows.

Un seul service est prévu : fal.ai. Il est affiché « Non qualifié », car **il n'a jamais été essayé avec une vraie clé**. Ses prix, ses délais et ses résultats réels ne nous sont pas connus. Il faut un compte chez ce service, et chaque envoi est payant.

1. Coupez l'interrupteur.
2. Fixez un budget du mois, en dollars. Il est à zéro au départ. Fixez aussi une limite chez le service : lui seul connaît la facture.
3. « Donner une clé… » ouvre une boîte de Windows. Windows garde la clé chiffrée.
4. « Essayer la clé » vérifie qu'elle fonctionne.

Dans le Studio, l'onglet « Agrandir » montre alors « Confier à fal.ai ». « Estimer le coût », puis « Envoyer… ». Windows demande votre accord à **chaque** envoi.

**Ce qui peut sortir** : une copie d'une photo **sans personne**, une à la fois, sans date, lieu ni nom. **Ce qui ne sort jamais** : une photo où quelqu'un est, ou pourrait être, et une photo en mode « Documentaire ». L'application n'envoie rien d'elle-même, même quand un calcul échoue ici.

La même page montre les envois, les dépenses et chaque connexion. Si un envoi est « Incertain », il n'est jamais refait tout seul, pour éviter de payer deux fois : cliquez sur « Chercher chez le service ».

### Les extensions

Une extension est un fichier .teraplug. Elle apporte des styles, des enchaînements ou des tables de couleurs, jamais un programme. « Ouvrir une extension… » montre son contenu, puis « Installer » l'ajoute. N'installez que ce qui vient d'une personne de confiance : l'auteur affiché est celui que le fichier annonce.

### Les serveurs d'outils (MCP)

Cette fonction s'adresse aux connaisseurs. Un serveur d'outils peut proposer des réglages à partir d'un texte que vous écrivez. Il ne reçoit jamais de photo, et rien n'est appliqué sans vous. Il faut d'abord couper l'interrupteur des services externes. Le texte que vous écrivez part chez ce serveur : n'y mettez rien de privé.

## 11. Stockage et sauvegardes

### La place sur le disque

Les agrandissements prennent beaucoup de place. Ils attendent dans les « Images de travail » jusqu'à l'export. Dans « Réglages », « Stockage » :

- « Place maximale » : automatique, ou un nombre de gigaoctets ;
- « Dossier » : un autre disque, au format NTFS. Beaucoup de clés USB sont refusées ;
- « Libérer de la place » : efface ce qui peut être recalculé.

### Vos sauvegardes

Le catalogue contient vos étoiles, étiquettes, albums, notes, retouches et réglages. Il est copié au premier lancement de chaque jour, sur ce PC.

**Vos photos ne sont pas dans la sauvegarde.** Copiez vous-même leurs dossiers sur un autre disque.

Une copie sur le même ordinateur ne protège pas d'une panne de disque. De temps en temps, branchez un disque externe et utilisez « Sauvegarder dans un dossier » (« Réglages », « Sauvegardes »).

## 12. Remettre une sauvegarde, et quand ça ne marche pas

### Remettre une sauvegarde

1. Ouvrez « Réglages », « Sauvegardes ».
2. Choisissez une copie dans la liste et cliquez sur « Vérifier ». Pour un disque externe, utilisez « Vérifier une autre sauvegarde ».
3. L'application dit si la copie est saine et ce qu'elle contient.
4. Cliquez sur « Remettre cette copie… » et confirmez dans la boîte de Windows. L'application se rouvre.

Ce que vous avez fait depuis cette copie est remplacé. Le catalogue d'avant devient lui-même une sauvegarde, « Catalogue remplacé » : vous pouvez y revenir. Vos fichiers photo ne sont pas touchés. Les travaux en cours sont abandonnés.

Si le catalogue ne s'ouvre plus au démarrage, l'application propose d'elle-même la dernière sauvegarde lisible.

### Problèmes courants

| Ce qui arrive | Ce qu'il faut faire |
|---|---|
| Une photo est introuvable | son fichier a bougé : « Introuvables », puis « Rechercher les originaux » |
| « Original modifié » | un autre logiciel a changé le fichier : importez-le de nouveau |
| Un curseur est bloqué ou limité | la photo est protégée : répondez dans l'onglet « Personnes » |
| L'agrandissement se fait sans IA | la raison est affichée ; souvent, il faut confirmer les personnes |
| Un calcul échoue ou l'écran clignote | « Réglages », « Stockage » : activez « Ne pas utiliser la carte graphique » |
| Le disque est plein | « Stockage », « Libérer de la place », ou un autre dossier |
| Le JPEG est refusé car trop grand | un JPEG a 65 535 pixels de côté au plus : prenez le PNG |
| Un travail a échoué | lisez la raison dans « Travaux », puis « Relancer » |

### Demander de l'aide

Dans « Réglages », « Confidentialité », « Préparer et relire » écrit un texte qui décrit l'état de l'application. Il ne contient ni photo, ni nom de fichier, ni nom de personne, ni clé. Relisez-le, enregistrez-le, puis donnez-le à la personne qui vous aide. Rien n'est envoyé par l'application.

## 13. Réglages et accessibilité

| Page | Ce qu'on y règle |
|---|---|
| « Affichage » | apparence, langue, taille du texte, animations, fond derrière la photo, mode Simple ou Expert |
| « Bibliothèque » | présentation des photos, import des sous-dossiers, analyse |
| « Modèles d'IA » | [chapitre 9](#9-les-modèles-dia) |
| « Stockage » | place, dossier, carte graphique, mémoire |
| « Export » | les choix proposés à chaque export |
| « Sauvegardes » | [chapitre 11](#11-stockage-et-sauvegardes) |
| « Services externes », « Extensions » | [chapitre 10](#10-services-externes-et-extensions) |
| « Confidentialité » | ce qui est promis, et la demande d'aide |
| « Clavier » | la liste des raccourcis |
| « Mises à jour » | fermée dans cette version |
| « À propos » | la version, les formats, les licences |

« Remettre les valeurs d'origine » n'agit que sur la page affichée et ne touche jamais vos photos.

**Pour mieux voir et mieux utiliser**

- « Taille du texte » : quatre tailles.
- « Apparence » : sombre, claire ou comme Windows.
- « Animations » : « Réduites » limite les mouvements à l'écran.
- Tout se fait au clavier : Tab passe d'un élément à l'autre, les flèches choisissent ou poussent un curseur, Échap ferme.
- « Raccourcis d'une seule touche » se coupe si vous tapez des lettres sans le vouloir. Les raccourcis avec Ctrl et F1 restent.

Le détail de ce qui est gardé et de ce qui peut sortir est dans la [politique de confidentialité](CONFIDENTIALITE.md).

## 14. Clavier

### Partout

| Touches | Action |
|---|---|
| Ctrl+K | trouver une action |
| Ctrl+F | rechercher une photo |
| Ctrl+O | importer des photos |
| Ctrl+Maj+O | importer un dossier |
| Ctrl+Z | annuler : la retouche dans le Studio, sinon le dernier rangement |
| Ctrl+Y ou Ctrl+Maj+Z | rétablir une retouche |
| Ctrl+E | exporter |
| G | aller à la bibliothèque |
| E | ouvrir dans le Studio |
| F1 | aide |

### Dans la bibliothèque

| Touches | Action |
|---|---|
| 1 à 5 | donner des étoiles |
| 0 | enlever les étoiles |
| P, X, U | retenir, écarter, sans choix |
| Flèches | passer d'une photo à l'autre. Maj étend le choix, Ctrl déplace sans choisir |
| Espace | ajouter à la sélection, ou l'en sortir |
| Entrée | ouvrir dans le Studio |
| Ctrl+A | tout sélectionner |
| Échap | annuler la sélection |
| Suppr | retirer de la bibliothèque |
| Maj+F10 | les actions de la photo |

Dans « Comparer en grand », les touches 1 à 4 retiennent une photo et Échap revient en arrière.

### Dans le Studio

| Touches | Action |
|---|---|
| 0 | image entière |
| 1 | taille réelle |
| + et - | zoomer, dézoomer |
| P | voir avant, puis après |
| B | pipette du gris |
| Page haut, Page bas | photo précédente, suivante |
| Flèches | déplacer l'image, le cadre, une poignée ou la séparation |
| Suppr | enlever la réparation, la tête ou le point de courbe choisi |

## 15. Désinstaller

Passez par les applications installées, dans les paramètres de Windows.

Le désinstallateur propose une case « Supprimer les données de l'application ». Elle n'est pas cochée d'avance.

- **Non cochée** : votre catalogue, vos sauvegardes et vos retouches restent. Une nouvelle installation les retrouve.
- **Cochée** : le catalogue, ses sauvegardes sur ce PC, les images de travail et les clés des services externes sont effacés. C'est définitif.

Dans les deux cas, vos photos, vos fichiers exportés et les sauvegardes faites dans un autre dossier restent en place. Si la case n'est pas cochée, Windows garde aussi les clés des services externes : « Oublier la clé », dans l'application, les efface.

## 16. Limites connues

Les plus utiles à connaître :

- L'installateur n'est pas signé, et l'application n'a été essayée que sur un ordinateur.
- Les photos HEIC des iPhone demandent deux extensions de Windows, dont une payante. La lumière HDR, la profondeur du mode Portrait et la vidéo d'une Live Photo ne sont pas reprises.
- Un TIFF de plusieurs pages n'est lu qu'à sa première page.
- La recherche des personnes peut oublier quelqu'un, ou voir quelqu'un là où il n'y a personne.
- Le détail ajouté par l'IA est estimé. Il n'a pas encore été jugé sur de vraies photos.
- Il n'y a ni recolorisation d'une photo en noir et blanc, ni correction de la déformation de l'objectif.
- Étiquettes, choix et retouches restent dans le catalogue : un autre logiciel ne les voit pas. Vos étoiles, elles, partent avec les fichiers exportés, sauf si vous choisissez de tout retirer.
- L'aperçu s'affiche en couleurs sRGB, même sur un écran plus riche.
- Le service externe n'a jamais été essayé avec une vraie clé.

La liste complète est dans les [limites connues](../KNOWN_LIMITATIONS.md).
