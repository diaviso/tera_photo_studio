# 16 — Plan de réalisation

## Règles
- Chaque phase produit une **version installable** que le titulaire essaie ([ADR-10](../ADR/ADR-10-increments.md)). Le périmètre 1.0 reste complet.
- Une phase commence quand le gate de la précédente est passé. Exception : l'entraînement du modèle maison (ADR-11) peut avancer en parallèle.
- Une fonction absente n'apparaît pas dans l'interface. Aucun bouton factice.
- Une preuve est une commande réellement exécutée avec son résultat. Sans machine ou sans droit : `BLOCKED`, jamais « probablement bon ».
- Le titulaire est prévenu avant toute dépense, tout compte à créer et toute démarche juridique.

## Phases
| Phase | Version | Ce que l'on peut essayer | Travail |
|---|---|---|---|
| P0 | — | Rien encore : essais techniques et compte rendu | Dépôt Git et CI, outillage verrouillé, schémas de contrats, images de test, expériences E1 à E8 ci-dessous |
| P1 | 0.1 | Importer un JPEG ou PNG, l'agrandir, comparer, exporter | Installateur non signé, fenêtre et navigation, catalogue minimal, file de travaux durable, worker image, orientation, agrandissement classique, mode Strict en classique complet, `export_guard`, comparateur simple |
| P2 | 0.2 | Gérer une vraie photothèque | Dossiers, projets, collections, recherche, étoiles, doublons, flou et exposition, grandes grilles, accueil et diagnostic matériel, réglages de base, français/anglais, sauvegarde automatique |
| P3 | 0.3 | Retoucher sérieusement, y compris les RAW | RAW, HEIC, TIFF, ICC, tous les réglages classiques, courbes, LUT, masques au pinceau, recadrage, historique, comparateur complet, aperçu en temps réel |
| P4 | 0.4 | Vérifier la protection des visages | Détection, état de couverture, masques de tête et cheveux, modes Strict, Pro et Documentaire, matrice du doc 19, revue, provenance |
| P5 | 0.5 | Améliorer avec l'IA locale | Catalogue signé, installation des modèles, processeur et Windows ML, agrandissement IA dosé, raccord visage/fond, restauration, nettoyage, masques assistés |
| P6 | 0.6 | Laisser le logiciel proposer | Diagnostic et suggestions, presets, cohortes et harmonisation, éditeur de workflows, commandes rapides |
| P7 | 0.7 | Traiter 500 photos | Assistant de lot, confirmation groupée, pause, reprise, plusieurs sorties, filigrane, planche-contact, rapport, mesures de vitesse |
| P8 | 0.8 | Brancher des services externes, si souhaité | Un fournisseur de bout en bout puis les autres, coûts et consentements, extensions déclaratives, MCP |
| P9 | 0.9 | Utiliser la version candidate | Restauration complète, mises à jour signées et retour arrière, aide, accessibilité, tous les réglages, désinstallation |
| P10 | 1.0 | Diffuser | Recette du doc 17, sécurité, licences, signature, corrections |

## Gates
« Livrées » : la fonction est complète. « Entamées » : une étape utile est livrée, testée et marquée `PARTIAL`. Un test partiel porte seulement sur ce qui existe à ce stade ; il est rejoué en entier plus tard.

| Phase | Fonctions livrées | Fonctions entamées | Tests complets | Tests partiels |
|---|---|---|---|---|
| P0 | — | — | E1–E8 | — |
| P1 | — | F01, F02, F08, F10, F15, F23, F24, F28 | — | T01, T06, T11, T19, T22, T26 |
| P2 | F01, F03 | F04, F25, F26, F27 | T02 | T01, T20, T21, T29 |
| P3 | F02, F05, F06, F14, F15, F24, F34 | F07, F08, F09, F23 | T03, T04, T05, T11, T30, T35 | T06, T07, T10, T19 |
| P4 | F11, F29, F32, F33 | F10 | T23, T25 | T08, T33, T34 |
| P5 | F07, F08, F09, F10, F12, F13, F20 | — | T06, T07, T08, T09, T16, T32 | T28 |
| P6 | F04, F16, F17, F19, F31 | — | T10, T12, T13, T15 | — |
| P7 | F18, F23, F35 | F30 | T14, T19, T28, T29, T33, T34 | T24 |
| P8 | F21, F22, F30 | — | T17, T18, T24 | — |
| P9 | F25, F26, F27, F28 | — | T01, T20, T21, T22, T26 | — |
| P10 | toutes, F01 à F35 | — | T27, T31, puis rejeu de T01 à T35 | — |

T27 (originaux intacts, aucune fuite) et T31 (captures d'écran) sont exécutés à **chaque** phase sur ce qui existe. En P4, les tests T08 utilisent un faux moteur hostile, réservé aux tests, qui tente de modifier les visages ; ils sont rejoués en P5 avec les vrais modèles.

## Expériences de P0
Chaque expérience est courte, son code est jetable, et sa conclusion est écrite dans l'ADR correspondante.

| ID | Question | Réussi si | Sinon |
|---|---|---|---|
| E1 | L'application s'installe-t-elle sans droits administrateur ? | installateur construit, installé et lancé sur un compte standard, hors connexion | corriger avant toute autre tâche |
| E2 | L'aperçu est-il assez rapide dans la vraie fenêtre ? | moins de 150 ms (p95) à 1600×1067, transport compris | aperçu réduit pendant le geste ; revoir l'ADR-01 |
| E3 | Les 16 bits, les RAW et les couleurs sont-ils exacts ? | aller-retour 16 bits sans écart ; un RAW par marque visée ; HEIC lu par Windows | format désactivé et affiché comme tel |
| E4 | L'accélération GPU marche-t-elle par Windows ML ? | même modèle sur processeur, NVIDIA et Intel, puis hors connexion | plan B CUDA (ADR-05) |
| E5 | Les workers sont-ils réellement isolés ? | lecture d'un original, du catalogue et accès réseau refusés | repli de l'ADR-04, affiché à l'utilisateur |
| E6 | Le raccord visage/fond est-il invisible ? | 20 photos au moins, trois observateurs, aucun collage visible à 100 % | classique complet pour les photos de personnes (ADR-06) |
| E7 | Quels modèles avons-nous le droit de livrer ? | fiche de droits par modèle, dont détection et segmentation tête/cheveux | modèle maison (ADR-11) |
| E8 | L'interface réelle peut-elle être testée automatiquement ? | un test ouvre l'application et clique ; pilote Edge de même version que WebView2 | recette manuelle documentée |

### Reliquats de P0
Quatre expériences restent partielles. Aucune ne concerne la version 0.1, qui agrandit sans IA des JPEG et des PNG. Chaque reliquat bloque la phase qui en dépend, pas P1.

| Reliquat | Bloque |
|---|---|
| E1 : compte standard distinct, ordinateur déconnecté | diffusion hors de cet ordinateur ; voir le bilan de P1 |
| E3 : HEIC, un CR3 et un RAF d'appareils reconnus | l'annonce de ces formats ; TIFF et WebP sont prouvés, voir le bilan de P3 |
| E6 : avis de trois observateurs sur le raccord | entrée en P5 |
| E7 : droits du modèle d'agrandissement | sortie de P5 |

E6 et E7 passent en premier : elles seules peuvent changer le produit lui-même. E6 utilise les modèles candidats **pour l'essai uniquement**, dans le respect de leurs licences ; rien n'en est distribué.

## Bilan de P1
Version 0.1 livrée le 24-12-2026. Preuves dans l'[ADR-14](../ADR/ADR-14-version-0.1.md), limites dans [KNOWN_LIMITATIONS.md](../KNOWN_LIMITATIONS.md).

| Test, sur ce qui existe | Résultat |
|---|---|
| T01 | bon : installation sans compte à créer, français et anglais, réglages conservés |
| T06 | bon : ×2 à ×8, grand côté, cadre, relecture ; 250 millions de pixels au plus |
| T11 | bon : volet, côte à côte, zoom, clavier |
| T19 | bon pour JPEG et PNG : transparence, profil, GPS, noms interdits, fichiers déjà présents ; disque plein non essayé |
| T22 | en partie : installation, réinstallation et désinstallation sans droits administrateur ; voir ci-dessous |
| T26 | en partie : fichiers piégés ou abîmés, original déplacé ou modifié, liens directs ; dossiers réseau et jonctions non essayés |
| T27 | bon : originaux identiques après 500 photos et après 3 coupures ; aucune connexion réseau |
| T31 | bon : 4 tailles, 2 thèmes, 200 % |

| Reliquat de T22 | Statut | Ce qu'il faut |
|---|---|---|
| Compte Windows standard distinct | BLOCKED | l'accord du titulaire pour créer un compte d'essai |
| Installation sur un ordinateur déconnecté | BLOCKED | couper Internet sur cet ordinateur pendant l'essai, ou une machine virtuelle |

P2 peut commencer : ces deux points ne touchent pas la photothèque. Ils restent exigés avant de donner l'application à quelqu'un d'autre.

## Bilan de P2
Version 0.2 en essai depuis le 25-12-2026. Preuves dans l'[ADR-15](../ADR/ADR-15-phototheque-0.2.md), limites dans [KNOWN_LIMITATIONS.md](../KNOWN_LIMITATIONS.md).

| Test, sur ce qui existe | Résultat |
|---|---|
| T01 | bon : accueil en trois pages, français et anglais, réglages conservés |
| T02 | bon : 100 fichiers, noms en toutes écritures, copies, ressemblances, étiquettes, recherche, originaux intacts |
| T20 | bon pour les réglages, la sauvegarde, la migration et les originaux retrouvés ; restauration à la main seulement |
| T21 | en partie : textes longs, 860 à 1920 points de large, 150 et 200 %, clavier ; lecteur d'écran non essayé |
| T27 | bon : originaux identiques après tri, retrait et effacement ; aucune connexion réseau |
| T29 | bon dans la fenêtre, avec 10 000 photos : ouverture 0,9 s, recherche 0,16 à 0,18 s, défilement 5 ms par image ; import de 10 000 petites photos en 9 min 18 s |
| T31 | bon : 68 captures, 4 tailles, 2 thèmes, 2 langues ; un texte coupé, corrigé |

| Reliquat | Statut | Ce qu'il faut |
|---|---|---|
| Compte Windows standard, ordinateur déconnecté, disque plein, dossier réseau | BLOCKED | inchangé depuis P1 |

## Bilan de P3
Version 0.3.0 en essai depuis le 25-12-2026. Installateur : 18 points sur 18 (installation, ouverture, réinstallation, désinstallation, données gardées). Preuves dans l'[ADR-16](../ADR/ADR-16-retouche-0.3.md) et l'[ADR-03](../ADR/ADR-03-formats.md), limites dans [KNOWN_LIMITATIONS.md](../KNOWN_LIMITATIONS.md).

| Test, sur ce qui existe | Résultat |
|---|---|
| T03 | en partie : 16 bits, orientation, profils, TIFF et WebP exacts ; 10 vrais RAW lus sur 13, 3 refusés avec leur raison ; HEIC : structure et refus vérifiés, pixels à prouver |
| T04 | en partie : réglages, valeur neutre, annulation, reprise et réouverture bons ; l'aperçu s'écarte de l'image finale de moins de 5 sur 255 ; tous les curseurs n'ont pas été bougés dans la fenêtre ; pas de variantes |
| T05 | bon : pinceau, bords doux, dégradé, ovale, cadre tiré à la souris, redressement sans coin vide, carré exact |
| T06 | bon, y compris à partir d'une photo retouchée ; ni marges, ni remplissage |
| T07 | en partie : la réduction du bruit est mesurée ; défloutage, carrés du JPEG, points brillants, franges et voile s'appliquent, mais leur effet n'est comparé à aucune image juste |
| T10 | bon pour les tables de couleurs et la balance des blancs ; pas de profil ICC importé |
| T11 | bon : volet, côte à côte, avant et après d'une touche, zoom, taille réelle, clavier |
| T19 | bon pour JPEG, PNG, TIFF et WebP : fichiers relus, couleurs, GPS, informations ; un RAW exporté en TIFF 16 bits depuis la fenêtre ; disque plein non essayé |
| T27 | bon : originaux identiques après retouche, cadrage, RAW et export ; aucune connexion en 25 secondes sur la version installée |
| T30 | en partie : recette refaite à l'identique, catalogues de la 0.1 et de la 0.2 repris, recette dépassée refusée ; pas d'essai propre à l'aperçu dépassé, que le code écarte |
| T31 | bon : tous les écrans et les six onglets du Studio, 4 tailles, 2 thèmes, 2 langues, 200 % ; aucun débordement |
| T35 | objectif tenu sur cet ordinateur rapide (24 fils), avec l'image allégée du geste : 95 % des images en 57 à 106 ms selon le curseur, 158 ms au pire ; l'image complète et un ordinateur modeste restent à mesurer |
| Essais des versions précédentes | bons, rejoués dans la fenêtre : `une`, `scenes`, `tri`, `doublons`, `introuvables`, `reglages`, `stockage`, `sauvegardes`, `ecrans`, `ancien`, `ancien-0.2`, `grand` |

| Reliquat | Statut | Ce qu'il faut |
|---|---|---|
| HEIC | BLOCKED | lecture écrite ([ADR-26](../ADR/ADR-26-photos-iphone.md)) ; pour la prouver, les deux extensions de Microsoft installées par le titulaire, ou un autre ordinateur |
| Un CR3 et un RAF d'appareils reconnus | NOT_STARTED | un fichier de chaque, ou ceux du titulaire |
| T07 : effet des corrections de détail | NOT_STARTED | en P5 : les comparer aux images de test `quality/`, déjà prêtes ; netteté adaptée à la taille du fichier final |
| T35 sur un ordinateur modeste, avec l'image complète et tous les réglages | NOT_STARTED | un autre ordinateur ; avant P9 |
| Alerte si le cadre coupe quelqu'un, pipette, avertissement pour un TIFF de plusieurs pages, raison exacte d'un refus | fait en P4 | - |
| Photos d'imprimerie (CMJN), profil ICC importé et épreuve à l'écran | fait en 0.9 | essayé dans la fenêtre (`epreuve`, `variantes`) |
| Variantes, choix des réglages à coller | fait en 0.9 | essayé dans la fenêtre (`epreuve`, `variantes`) |
| Légendes et droits (IPTC, XMP) | fait en 0.9 | essayé dans la fenêtre (`epreuve`, `variantes`) |
| Étoiles lisibles par un autre logiciel | fait en 0.9 | lues par l'Explorateur de Windows, avec le titre et les droits |
| Compte Windows standard, ordinateur déconnecté, disque plein, dossier réseau | BLOCKED | inchangé depuis P1 |

Le gate de P3 n'est donc pas passé en entier. Rien de tout cela n'est retiré du périmètre 1.0.

## Bilan de P4
Version 0.4.0 en essai depuis le 25-12-2026. Installateur : 19 points sur 19 (installation, modèles livrés, ouverture, aucune connexion en 25 s, réinstallation, désinstallation, données gardées). Contrôle complet : 16 sur 16. Aperçu d'une photo de 24 mégapixels, sur secteur : 95 % des images en 76 à 109 ms selon le curseur ; 152 à 235 ms, au-delà de l'objectif, sur batterie avec un jeu ouvert. Preuves dans l'[ADR-12](../ADR/ADR-12-couverture.md) et l'[ADR-17](../ADR/ADR-17-modes-0.4.md), limites dans [KNOWN_LIMITATIONS.md](../KNOWN_LIMITATIONS.md).

| Test, sur ce qui existe | Résultat |
|---|---|
| T08 | en partie : en Strict, la tête garde chaque bit jusqu'au fichier ; un faux moteur qui modifie une tête est refusé ; **aucun vrai visage essayé** |
| T23 | bon : rapport à l'écran et à côté du fichier, sans nom, dossier ni position ; second moteur qui relit chaque fichier |
| T25 | bon sans IA : Documentaire refuse tout changement de contenu, sa sortie est confirmée dans Windows ; à rejouer en P5 avec l'IA |
| T27 | bon : originaux identiques, aucune connexion sur la version installée |
| T31 | bon : tous les écrans, 4 tailles, 2 thèmes, 2 langues, 200 % ; aucun débordement |
| T33 | en partie : trouver, protéger, confirmer d'un coup ; 500 images calculées importées et regardées en 10 min 20 s, agrandies en 3 min 51 s, exportées en 5 min 30 s ; l'assistant de lot est en P7 |
| T34 | en partie : un résultat « à vérifier » ne sort jamais sans avis |

| Reliquat | Statut | Ce qu'il faut |
|---|---|---|
| Recherche des personnes sur de vrais visages : tous âges, teints, coiffures, voiles, profils, personnes de dos | BLOCKED | des portraits autorisés par écrit (H4) ; **sans eux, la promesse « visages protégés » n'est pas démontrée** |
| Seuils du mode Pro | BLOCKED | les mêmes portraits |
| Compte Windows standard, ordinateur déconnecté, disque plein, dossier réseau | BLOCKED | inchangé depuis P1 |

Le gate de P4 n'est donc passé que pour ce qui se mesure sans vrai visage.

## Bilan de P5 et P6
Les deux phases sortent ensemble, en version 0.6.0, le 26-12-2026 : l'assistant et les enchaînements se servent de l'IA de la P5, et une version sans l'autre aurait demandé deux séries d'essais. Preuves et mesures : [ADR-18](../ADR/ADR-18-modeles-0.5.md), [ADR-19](../ADR/ADR-19-agrandissement-0.5.md), [ADR-20](../ADR/ADR-20-automatisation-0.6.md). Limites : [KNOWN_LIMITATIONS.md](../KNOWN_LIMITATIONS.md).

| Test, sur ce qui existe | Résultat |
|---|---|
| T07 | en partie : l'effet sur le bruit est mesuré ; pas de moiré |
| T08 | en partie : l'IA ne reçoit jamais les pixels d'une personne protégée, la tête garde chaque bit ; aucune tête comptée à l'œil sur de vraies photos |
| T09 | en partie : nettoyage au pinceau, couleurs proches et ciel ; interdits sur une personne et en mode Documentaire ; ni recolorisation, ni remplissage par IA |
| T10, T12 | bons, sur des images calculées |
| T13 | bon : mesures dites, rien d'appliqué sans clic, aucune connexion ; seuils réglés sur des images calculées |
| T15 | bon : boucles et étapes inconnues refusées, essai photo par photo sans rien écrire |
| T16 | bon avec un faux serveur : empreinte fausse, coupure, disque court, retour au modèle précédent ; le vrai catalogue attend la clé de l'éditeur |
| T25 | bon, IA comprise |
| T28 | en partie : carte graphique NVIDIA et processeur ; le processeur prend le relais ; AMD non essayé |
| T22 | 19 points sur 19 : installation, ouverture sans aucune connexion en 25 s, réinstallation, désinstallation, données gardées ; un seul ordinateur, non signé |
| T27 | bon : originaux inchangés à chaque essai, aucune connexion |
| T31 | bon : captures en français et en anglais, relues par programme : rien ne déborde |
| T33 | bon : 100 photos importées, agrandies puis exportées ; reprise après une coupure |

Contrôle complet : 16 points sur 16. Sur la photo d'essai de 24 millions de pixels, un curseur répond en 0,09 seconde ou moins dans 95 % des cas, entre 13 et 19 images par seconde.

| Reliquat | Statut | Ce qu'il faut |
|---|---|---|
| Qualité du détail ajouté sur de vraies photos | BLOCKED | l'avis de personnes qui regardent ; les nombres ne disent pas si c'est beau |
| Catalogue de modèles en ligne | BLOCKED | la clé de signature de l'éditeur, à créer et à garder hors ligne |
| Recolorisation, remplissage d'un grand vide | NOT_STARTED | un modèle gratuit dont les droits sont clairs |
| Carte graphique AMD | BLOCKED | un ordinateur qui en a une |

## Bilan de P7, P8 et P9
Les trois phases sortent ensemble, en version 0.9.0 : elles étaient prêtes en même temps, et trois installateurs auraient demandé trois fois les mêmes essais. Aucun essai n'est retiré. Preuves : [ADR-23](../ADR/ADR-23-lots-0.7.md), [ADR-21](../ADR/ADR-21-services-externes-0.8.md), [ADR-22](../ADR/ADR-22-version-candidate-0.9.md), [ADR-24](../ADR/ADR-24-variantes-et-impression-0.9.md). Limites : [KNOWN_LIMITATIONS.md](../KNOWN_LIMITATIONS.md).

### P7, traiter 500 photos
| Test, sur ce qui existe | Résultat |
|---|---|
| T14 | bon sur des images calculées : lot de 500 mené jusqu'au bout dans la fenêtre en 15 min 15 s (import 7 min 39 s, agrandissement 2 min 37 s, enregistrement 3 min 38 s, 500 fichiers, aucun échec) ; lot de 100 ; annulation en 0,8 s puis relance ; trois arrêts brutaux dans un lot de 30, repris sans perte ni doublon |
| T19 | bon : quatre formats, transparence, profils, position GPS, noms interdits, fichiers déjà présents, planche-contact ; disque plein non essayé |
| T28 | en partie : NVIDIA et processeur ; AMD non essayé |
| T29 | bon sur secteur, avec 10 000 photos : ouverture 1,4 s, recherche 0,16 à 0,22 s, défilement 5 ms par image, tout choisir 0,16 s. Sur batterie, avec d'autres essais en même temps, une recherche a pris 0,49 s, au-delà de la limite d'essai de 0,44 s |
| T33 | bon sur des images calculées : lot mené sans intervention, confirmation groupée |
| T34 | bon : un contrôle par fichier, filigrane jamais posé sur une personne, dimensions exactes ; une photo refusée à l'export est comptée, nommée, avec sa raison |

### P8, services externes facultatifs
| Test, sur ce qui existe | Résultat |
|---|---|
| T17 | bon avec un faux service local : refus de clé, service débordé, réponse abîmée, délai dépassé, envoi incertain jamais répété, accord et budget ; **aucun essai avec une vraie clé** |
| T18 | bon : serveur d'outils hostile, fichiers et réseau hors périmètre refusés, aucun programme lancé |
| T24 | bon : mesure réelle de l'ordinateur ; ce qui n'est pas mesuré est dit ; dépenses réservées, réelles et incertaines séparées |

### P9, version candidate
| Test, sur ce qui existe | Résultat |
|---|---|
| T01, T20 | bons : langues, réglages gardés, sauvegarde, restauration depuis l'écran, remise à zéro par groupe |
| T21 | bon pour ce qui se mesure : français et anglais, 860 à 1920 points de large, texte à 200 %, clavier, animations réduites, noms lus par un lecteur d'écran ; aucune personne qui utilise un lecteur d'écran ne l'a essayée |
| T22 | en partie : installateur 0.9.0, 19 points sur 19 : ouverture sans aucune connexion en 25 s, fermeture complète, réinstallation, désinstallation, données gardées ; un seul ordinateur, compte standard non essayé, non signé ; mise à jour falsifiée refusée et retour en arrière essayés avec une clé d'essai |
| T26 | en partie : fichiers piégés, liens directs, jonctions, original déplacé ou modifié ; dossiers réseau non essayés |

| Reliquat | Statut | Ce qu'il faut |
|---|---|---|
| Service externe avec une vraie clé | BLOCKED | un compte, une clé et un petit budget, si le titulaire en veut un |
| Mises à jour depuis Internet, modèles à télécharger | BLOCKED | la clé de signature de l'éditeur et un lieu de publication |
| HEIC | BLOCKED | un ordinateur avec les extensions de Microsoft, et de vrais fichiers |
| Compte Windows standard, ordinateur sans Internet, disque plein, dossier réseau | BLOCKED | l'accord du titulaire, ou une machine d'essai |
| Fichiers et profils d'un vrai imprimeur | BLOCKED | un exemplaire de chaque |

## Sous-tâches de chaque phase
1. Fixer schémas et migrations avant l'interface.
2. Implémenter l'action entière : chargement, vide, succès, échec, bloqué, hors ligne, annulation.
3. Écrire les tests positifs et négatifs, y compris les refus.
4. Montrer un moteur indisponible comme tel, jamais une image simulée.
5. Contrôler captures, clavier et persistance des réglages.
6. Vérifier que les originaux n'ont pas changé.
7. Construire l'installateur de la version et remettre un compte rendu en langage simple : ce qui marche, ce qui manque, ce qu'il faut essayer.

## Registre
Le suivi est dans [IMPLEMENTATION_STATUS.md](../IMPLEMENTATION_STATUS.md). États : `NOT_STARTED`, `IN_PROGRESS`, `PARTIAL`, `VERIFIED`, `BLOCKED`. `VERIFIED` exige que tous les tests liés soient passés en entier. Tenir aussi `CHANGELOG.md` et, dès P1, `KNOWN_LIMITATIONS.md`. Aucun TODO ne remplace un test. Une dette critique bloque la version.

## Prompt de lancement
> Tu es l'ingénieur responsable de TeraPhoto Studio. Lis AGENTS.md, les ADR et les 20 documents numérotés, puis exécute P0 en commençant par E6 et E7. Ne commence pas par une interface factice. Livre à chaque phase une version installable, testée, avec un compte rendu en langage simple. Respecte chaque règle IdentityLock et de sécurité. N'invente ni licence, ni format, ni coût, ni performance. Préviens-moi si une machine, un droit ou un compte manque.
