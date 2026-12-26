# Limites connues

Version 0.9, 26 décembre 2026. Ce que l'application ne fait pas, ou fait à moitié. Les fonctions des étapes suivantes sont dans le [plan](docs/16_PLAN_IMPLEMENTATION.md).

## Installation
| Limite | Conséquence | Prévu |
|---|---|---|
| Installateur non signé | Windows affiche « Éditeur inconnu » | signature avant la 1.0 (ADR-08) |
| WebView2 n'est pas inclus | s'il manque, l'installateur le télécharge chez Microsoft ; il est déjà présent sur Windows 11 | version hors connexion en P9 |
| Mises à jour écrites, mais fermées : ni clé de l'éditeur, ni adresse | réinstaller par-dessus ; le catalogue reste | dès que la clé existe (ADR-22) |
| La réception d'une mise à jour ne montre pas son avancement | attendre la fin ; elle ne s'arrête qu'en fermant l'application | - |
| On ne revient qu'à une version dont l'installateur a été gardé | garder chaque installateur et son fichier `.teramaj` | - |
| Essayée sur un seul ordinateur, Windows 11 | comportement inconnu ailleurs | P9 |
| L'absence de connexion dépend de réglages de WebView2, que Microsoft met à jour seul | une mise à jour pourrait rouvrir un contact avec Microsoft | contrôle à chaque version (ADR-14) |
| Non essayés (BLOCKED) : compte Windows standard séparé, installation sans Internet, disque plein, photos sur un dossier réseau | comportement non garanti dans ces cas | avant toute diffusion |

## Modèles d'IA à installer
| Limite | Conséquence | Prévu |
|---|---|---|
| Le catalogue n'est pas encore signé : la clé de l'éditeur n'existe pas | aucun modèle ne s'installe depuis Internet, et l'application le dit ; importer un fichier `.onnx` reste possible | clé à créer par le titulaire (ADR-18) |
| Le téléchargement depuis le vrai site n'a pas été essayé, ni le modèle de débruitage | un modèle qui ne convient pas sera refusé à l'installation | dès que la clé existe |
| Un modèle importé doit tenir dans un seul fichier de 512 Mo, avec une image en entrée et une en sortie | les autres sont refusés avec leur raison | - |

## Agrandissement par IA
| Limite | Conséquence | Prévu |
|---|---|---|
| Qualité jamais jugée à l'œil : 121 vraies photos agrandies sans panne, mais personne ne les a regardées | comparer à 100 % avec la méthode classique avant d'exporter | photos autorisées et avis de trois personnes (ADR-06) |
| Le modèle ne nettoie pas les défauts d'un JPEG très compressé | il peut les accentuer | - |
| Une photo de deux personnes ou plus reste protégée en entier jusqu'à votre réponse | elle est agrandie sans IA | quand la recherche aura été mesurée sur de vrais portraits |
| Un seul ordinateur essayé, avec une carte NVIDIA | vitesse et résultat inconnus sur une carte AMD | P9 |

## Photos
| Limite | Conséquence | Prévu |
|---|---|---|
| Photos HEIC (iPhone) : jamais essayées sur une vraie photo d'iPhone | aucune sur cet ordinateur ; les essais se font sur des fichiers calculés de même structure. Transparent et HDR refusés ; HDR ajouté, profondeur et Live Photo non repris | un essai sur de vraies photos, ici ou chez l'ami ([ADR-26](ADR/ADR-26-photos-iphone.md)) |
| RAW d'appareils trop récents pour LibRaw 0.22.2 : Canon EOS R6 Mark III, Fujifilm X-T30 III, Sony ILCE-7M5 | refusés avec un message plutôt qu'ouverts avec de fausses couleurs | quand LibRaw les reconnaîtra |
| Dix modèles d'appareils RAW essayés ; aucun fichier Canon CR3 ni Fujifilm RAF d'un appareil reconnu | un autre appareil peut mal s'ouvrir | vos propres fichiers RAW |
| Couleurs des RAW non comparées à une mire, ni au logiciel de la marque | l'image peut paraître plus neutre que le JPEG de l'appareil, dont le style n'est pas repris | - |
| TIFF de plusieurs pages | seule la première page est lue ; le bilan de l'import le dit | - |
| TIFF à plans séparés ou à palette, WebP animé | refusés, avec leur raison | - |
| JPEG et TIFF d'imprimerie (CMJN) sans profil de couleur intégré, JPEG CMJN sans marqueur Adobe, TIFF CMJN compressé en JPEG | refusés, avec leur raison : leurs vraies couleurs sont inconnues | - |
| Lecture du CMJN vérifiée sur des fichiers fabriqués par calcul | aucun fichier d'un imprimeur n'a été essayé | vos propres fichiers |
| Légendes : titre, description, auteur, droits et mots-clés seulement | les autres champs IPTC et XMP ne sont ni montrés, ni recopiés ; on ne peut pas les modifier ici, ni chercher une photo par son titre | - |
| Légende exportée en XMP seulement | un vieux logiciel qui ne lit que l'IPTC ne la verra pas | - |
| Légende non lue dans les CR3, les RAF et les BigTIFF, ni dans un XMP placé après l'image d'un PNG ou étalé sur plusieurs blocs d'un JPEG | l'écran dit qu'aucune légende n'est écrite, alors qu'il peut y en avoir une | - |
| Fichier de 1 Go au plus, résultat de 250 millions de pixels au plus | au-delà, la photo n'est pas traitée et la raison est affichée | - |

## Retouche
| Limite | Conséquence | Prévu |
|---|---|---|
| La recherche des personnes a répondu sur 162 vraies photos, sans que personne vérifie à l'œil chaque tête (ADR-12) | une tête oubliée reste possible. Regarder les zones colorées dans l'onglet Personnes, surtout pour les enfants, les coiffures, les voiles, les profils et les personnes de dos | avec les portraits autorisés du titulaire |
| Elle peut oublier une personne | l'ajouter à la main dans l'onglet Personnes ; une photo où rien n'est trouvé reste protégée en entier tant qu'on n'a pas confirmé | - |
| Dès deux personnes, elle ne se fie plus à elle-même | la photo reste protégée en entier jusqu'à votre regard : sur des groupes dessinés, elle en oubliait une sur 10 photos parmi 92 (ADR-12) | quand elle aura été mesurée sur de vrais portraits |
| Elle peut voir quelqu'un là où il n'y a personne | 4 vraies photos sans personne sur 10 sont encore dites incertaines. La photo reste protégée en entier ; « Il n'y a personne » le corrige, photo par photo | - |
| « Il n'y a personne sur cette photo » lève toute protection | si l'application a cru voir quelqu'un, Windows demande confirmation ; si elle n'a rien vu, la réponse suffit. « Revenir à l'avis de l'application » l'annule | - |
| La tête, les cheveux et une marge sont protégés, pas les mains ni le corps | en Strict, seules la lumière et la couleur y changent, dans des limites ; un tatouage ou une main peut recevoir la retouche du décor | - |
| Netteté, bruit et flou se jugent à 100 % | sur la photo entière, réduite à l'écran, leur effet se voit mal | - |
| Vitesse des curseurs mesurée sur un seul ordinateur, rapide (24 fils) | sur une photo de 24 millions de pixels : 13 à 20 images par seconde, presque toujours en 0,11 seconde ou moins, 0,16 au pire. Un ordinateur modeste sera plus lent, comme une photo où tous les réglages et la réduction du bruit servent à la fois | mesure sur un ordinateur modeste avant P9 |
| La photo affichée est allégée pendant qu'un curseur bouge | elle est un peu moins fine, sans que l'écran le dise ; l'image complète est calculée 0,16 seconde après le dernier mouvement | - |
| Le défloutage ne rattrape qu'un flou léger et régulier | une photo bougée ou mal mise au point reste floue | - |
| Seul l'effet de la réduction du bruit est mesuré par un essai | netteté, défloutage, voile, carrés du JPEG, points brillants et franges colorées s'appliquent, sans preuve chiffrée qu'ils améliorent la photo : juger à 100 % avant d'exporter | - |
| La netteté se calcule avant l'agrandissement | elle n'est pas adaptée à la taille du fichier final | - |
| Seules les têtes sont surveillées par l'alerte du cadre | un bras, un chien ou un bâtiment coupé n'est pas signalé | - |
| Moiré : la couleur seulement, vagues de 24 pixels environ au plus | un moiré gris reste ; à pleine force, un trait de couleur de quelques pixels pâlit ; indisponible si une personne est protégée ; jugé sur des images calculées | - |
| Déformation d'objectif non corrigée | seules les franges colorées le sont | - |
| Pas de recolorisation d'une photo en noir et blanc, ni de remplissage d'un grand vide par l'IA | le pinceau à réparer recopie un endroit de la photo : il suffit pour une poussière, une rayure ou un petit objet | quand un modèle gratuit aux droits clairs aura été trouvé |
| Le ciel et les couleurs proches se trouvent par calcul, pas le sujet | le ciel est cherché en haut de la photo : vérifier avec « Voir la zone » ; un sujet qui n'est pas une personne se peint à la main | - |
| Une photo n'a qu'une variante ouverte à la fois | l'export, les lots, la vignette et la bibliothèque prennent celle-là ; deux variantes ne se comparent pas côte à côte | - |
| Un groupe de réglages se colle en entier | on choisit la lumière, la couleur, les courbes… mais pas un seul curseur ; une copie s'oublie à la fermeture | - |
| Le modèle de nom des fichiers s'oublie à la fermeture | l'application revient au nom habituel ; un travail en lot garde ses propres noms | - |
| Tables de couleurs `.cube` | une table faite pour la vidéo « log » donne de fausses couleurs | - |
| L'épreuve à l'écran est une estimation | ni la teinte du papier ni la profondeur du noir ne sont imitées ; l'affichage se limite au sRGB et l'écran n'est pas étalonné : seul un tirage d'essai fait foi | - |
| Couleurs perdues avec un profil importé : seuil choisi par calcul | une petite perte peut passer inaperçue ; aucun profil d'imprimeur n'a été essayé | - |
| Un profil importé sert à l'épreuve, pas à l'export | le fichier garde l'un des quatre espaces de l'application : l'imprimeur fait la conversion | - |
| Profils ICC de 16 Mio ou plus, de version 5, de scanner ou d'appareil photo | refusés, avec leur raison | - |

## Modes, contrôle et provenance
| Limite | Conséquence | Prévu |
|---|---|---|
| Seuils du mode Pro réglés sans vrai visage | sur un portrait, l'avis peut être demandé trop souvent ou pas assez : comparer à 100 % avant d'accepter | sur des portraits autorisés |
| Un seul endroit est montré par contrôle | celui du plus grand écart de couleur ; les pertes de détails restent mesurées sur toutes les personnes ensemble | - |
| Un JPEG ne garde pas un visage au bit près | la compression change légèrement tous les pixels ; pour une fidélité exacte, exporter en PNG, en TIFF ou en WebP | - |
| Quitter le mode Documentaire ne crée pas d'office une seconde retouche | créez une variante avant de changer de mode pour garder la documentaire à côté ; sinon elle reste une étape de l'historique | - |
| Mode Restauration absent | il est refusé, avec sa raison | - |
| Le contrôle part de la photo telle que le moteur l'a lue | une lecture faussée ne serait pas vue ; le moteur est isolé et vérifié par son empreinte à chaque démarrage | - |
| Le rapport de provenance n'est pas signé | il informe, il ne prouve pas : n'importe qui peut en écrire un | - |
| Résultats faits avant la 0.4 | leur rapport ne dit pas quel moteur les a calculés ; refaire l'agrandissement | - |

## Photothèque
| Limite | Conséquence | Prévu |
|---|---|---|
| Flou, lumière et ressemblance sont estimés par calcul | une photo volontairement floue ou sombre est signalée à tort ; rien n'est écarté tout seul | - |
| Une série se reconnaît à l'heure, à l'appareil et aux couleurs | des photos sans date, ou venues de deux appareils, restent séparées : les réunir à la main | - |
| Une sauvegarde remise peut citer un style d'une extension retirée depuis | réinstaller l'extension | - |
| Une sauvegarde ne contient pas les photos | copier aussi ses dossiers de photos sur un autre disque | - |
| « Annuler » un rangement ne vaut que jusqu'à la fermeture | après une réouverture, corriger à la main ; les retouches, elles, gardent leur historique | - |
| Le dossier des images de travail doit être sur un disque NTFS | une clé USB en FAT32 ou exFAT est refusée, avec un message | - |
| Étiquettes, choix et retouches restent dans le catalogue | seules les étoiles et la légende d'origine partent avec les fichiers exportés ; vos photos d'origine ne sont jamais complétées | - |

## Résultat
| Limite | Conséquence | Prévu |
|---|---|---|
| L'agrandissement par IA n'a été mesuré que sur des images calculées | sur vos photos, comparer à 100 % avant de garder le résultat | - |
| Le modèle estime les détails, il ne les connaît pas | un détail ajouté peut être faux ; le rapport le dit. Jamais sur une personne protégée | - |
| Dégradés très colorés, mires et motifs d'un pixel | le modèle en change les tons ; l'application le voit et garde la méthode classique | - |
| JPEG très compressé | l'IA ne nettoie pas ses défauts et pourrait les accentuer ; pas mesuré | - |
| WebP écrit sans perte seulement | fichier plus lourd qu'un WebP avec perte, 16 383 pixels de côté au plus | - |
| Aperçu en couleurs sRGB | un écran à couleurs étendues n'est pas exploité ; le fichier exporté peut garder des couleurs plus larges | - |
| Carte graphique : seulement pour l'agrandissement par IA, essayé sur une carte NVIDIA | ailleurs, le processeur ; 12 millions de pixels en ×2 y demandent une demi-minute environ | - |
| Images de travail limitées à 30 % de la place libre, de 2 à 60 Go, sauf autre choix dans les réglages | un ancien résultat peut être recalculé au moment de l'export, à l'identique | - |

## Lots, filigranes et planches
| Limite | Conséquence | Prévu |
|---|---|---|
| Un lot suspendu termine d'abord la photo en cours | l'arrêt prend jusqu'à la durée d'une photo ; suspendre cette photo seule l'arrête tout de suite, mais elle repart du début | - |
| Un filigrane refuse une photo dont les personnes ne sont pas délimitées | confirmer les personnes dans l'onglet Personnes, répondre pour toutes dans la vue « Sans personne » de la bibliothèque, ou choisir un format avec une marge de papier | - |
| Un enchaînement qui écrit plusieurs formats ne dit pas quand un seul est impossible | pour une image de plus de 16 383 pixels de côté, le WebP manque sans message ; les autres fichiers sont écrits | - |
| Logo de 2048 pixels de côté au plus | un logo plus grand est réduit | - |
| Planches-contact en JPEG et au format A4 seulement | un autre papier demande de les redimensionner ailleurs | - |

## Services externes et extensions
| Limite | Conséquence | Prévu |
|---|---|---|
| Aucun service n'a servi avec une vraie clé | affiché « non qualifié » ; prix, délais et résultats réels sont inconnus | essai avec la clé du titulaire, s'il le souhaite |
| Photos sans personne, une à la fois, 24 mégapixels au plus | tout le reste s'agrandit sur l'ordinateur | - |
| Le montant facturé demande une clé qui peut lire la facturation | sinon la dépense reste « estimée » | - |
| Les fichiers reçus d'un service ne sont pas comptés dans « Stockage » | ils partent avec la photo, quand elle est supprimée du catalogue | - |
| Serveurs d'outils : https et jeton fixe seulement | ni programme local, ni connexion par compte | - |
| Une extension ne peut pas contenir un style qui demande une table de couleurs | installer la table et le style à part | - |

## Licences
Au relevé de la version 0.1, 11 bibliothèques sur 266 ne fournissaient pas de fichier de licence dans leur paquet. Leur licence est connue et citée dans `licences-tierces.txt`, sans son texte. Le compte est à refaire avec l'installateur de la 0.3, qui ajoute LibRaw, libjpeg-turbo et zlib, textes compris. À compléter avant toute diffusion.
