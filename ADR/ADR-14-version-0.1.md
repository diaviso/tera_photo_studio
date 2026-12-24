# ADR-14 — Version 0.1 : agrandissement, données, contrôle
**Statut :** DÉCIDÉE · 24-12-2026

## Contexte
La version 0.1 doit importer, agrandir, comparer et exporter sans IA. Les documents laissaient ouverts la méthode d'agrandissement, la place des données et la tolérance du contrôle d'export.

## Décisions

### 1. Agrandir dans le domaine perçu, avec dépassement limité
Le doc 04 demande un calcul en lumière linéaire. Pour l'agrandissement, il est remplacé par un Lanczos 3 sur la courbe sRGB étendue, où chaque dépassement est limité à 25 % de l'écart entre les deux pixels voisins. La réduction garde la moyenne exacte en lumière linéaire.

| Mesure, plus haut est mieux | Linéaire | Retenu |
|---|---|---|
| ×2, 14 vraies photos | 30,49 dB | **31,72 dB** |
| ×4, 14 vraies photos | 25,53 dB | **26,31 dB** |

En lumière linéaire, un liseré sombre apparaît au bord des zones claires. Le domaine perçu le partage entre clair et foncé.

### 2. Les originaux restent où ils sont
- L'import lit le fichier, en garde l'empreinte et l'adresse. Il ne copie ni ne déplace rien.
- Un original modifié ou absent est signalé ; il n'est jamais remplacé en silence.
- Les données sont dans `%LOCALAPPDATA%\TeraPhotoStudio` : `catalog/`, `logs/` (codes seulement), `work/`. Seul `work/` est ouvert au moteur photo.
- Les images de travail se recalculent à l'identique : leur place est limitée et les plus anciennes s'effacent.

### 3. Le moteur photo est isolé et reconnu
Il tourne dans un AppContainer, sans réseau ni accès aux photos : le cœur lui passe une copie. Son empreinte est fixée à la compilation ; un autre programme à sa place est refusé. Si Windows refuse l'isolement, l'application ne démarre pas.

### 4. Le contrôle refait tout le calcul
En mode Strict sans IA, le contrôle recalcule l'agrandissement à partir de l'original et compare chaque pixel. Après l'export, le fichier écrit est relu. PNG : égalité exacte. JPEG : écart moyen par carré de 8 × 8 pixels, limité selon la qualité.

| Qualité | Écart maximal constaté | Limite |
|---|---|---|
| 60 | 10,1 | 12,5 |
| 80 | 5,6 | 7 |
| 95 et plus | 2,2 | 3 |

Constat sur 26 photos et 4 images de synthèse. Qualité minimale proposée : 60.

### 5. Un export ne remplace jamais un fichier
Écriture sous un nom provisoire, contrôle, puis publication en une opération. Si le nom existe, l'utilisateur choisit entre un nouveau nom et passer.

### 6. L'aperçu passe par la mémoire partagée
Chaque image porte un numéro, écrit avant et après les pixels : une image à moitié remplacée est jetée. Il est converti en sRGB, et l'interface le dit.

### 7. Aucun moteur photo ne survit à l'application
Le moteur naît déjà rattaché à l'application : si elle s'arrête brutalement, Windows l'arrête aussi. Avant, une coupure au mauvais instant laissait un moteur en pause. Son identité d'isolement est créée une seule fois ; la recréer à chaque lancement faisait échouer des démarrages simultanés.

### 8. Une couleur par action, des animations qui informent
Demande du titulaire du 24-12-2026. Le doc 02 fixe les couleurs, les fonds et les mouvements. Chaque animation suit un évènement réel du cœur ; aucune n'invente d'avancement. Le réglage « Animations réduites » et celui de Windows sont respectés.

### 9. Licences des bibliothèques
La licence MPL-2.0 est acceptée pour des bibliothèques utilisées sans modification : elle oblige à indiquer leur code source, pas à publier le nôtre. Les textes sont joints à l'installation. Avis juridique conseillé avant une vente.

### 10. L'affichage ne peut joindre personne
WebView2, le composant d'affichage de Microsoft, demandait de lui-même sa configuration à `config.edge.skype.com`, avec un numéro d'installation et la version de Windows. Aucune photo n'était concernée, mais l'application promet de ne pas utiliser Internet. Il démarre désormais sans aucune recherche d'adresse extérieure ni proxy.

Un second contact passait à côté de ce blocage : sa bibliothèque de comptes Microsoft (`oneauth.dll`) ouvrait une connexion vers Office à chaque ouverture, environ 2,5 s après le lancement, dans une session Windows réelle. Son contenu n'a pas été lu. Les réglages `msOneAuthWAM` et `msForceOneAuthWAM`, coupés ensemble, empêchent son chargement ; un seul ne suffit pas. Mesuré en alternance : aucune connexion lors de 5 ouvertures sur 5 avec les deux réglages coupés, une connexion lors des 5 ouvertures témoins.

Microsoft peut changer ces options : l'essai d'installation contrôle les connexions à chaque version. En P8, les services en ligne passeront par le cœur Rust, jamais par l'affichage.

### 11. Une fenêtre technique protégée
Tauri écoute Windows par une fenêtre invisible. Si une demande de fermeture tombait sur elle avant la vraie fenêtre, l'application restait en mémoire sans fenêtre et empêchait toute nouvelle ouverture. Constaté sur la version installée, reproduit, corrigé : cette fenêtre ignore désormais la demande. À retirer si tao corrige ce point ; l'essai `arret` le dira.

## Conséquences
- Le contrôle double le temps de calcul. C'est le prix d'une preuve indépendante.
- Aucune détection de visage en 0.1 : la couverture reste « incertaine » et tout est traité sans IA.
- L'interface se passe de Zustand et de TanStack Virtual, cités au doc 01 : quelques dizaines de lignes maison suffisent.

## Preuves (24-12-2026, machine de référence)
Essais rejoués sur la version installée, sauf la mémoire et les 80 coupures, mesurées sur l'application construite. Images calculées. Les définitions sont dans le doc 14.

| Essai | Résultat |
|---|---|
| Installation, réinstallation, désinstallation | 18 points bons sur 18 ; aucune connexion en 25 s |
| Fermeture, même quand Windows ferme toutes les fenêtres | le programme sort de la mémoire en 1,1 s |
| Une photo 1500 × 1000, ×2 | agrandie et contrôlée en 0,4 s ; fichier exporté relu |
| 100 photos 1200 × 800, ×2 | import 5 s, agrandissement 29 s, export 34 s |
| 500 photos 1200 × 800, ×2 | import 23 s, agrandissement 2 min 36, export 2 min 30 ; 500 fichiers relus, originaux identiques |
| Mémoire pendant le lot de 500 | application 72 Mo au plus ; affichage entre 780 et 830 Mo, sans hausse continue |
| 3 coupures brutales pendant un lot de 30 | reprise à chaque fois, 30 photos sur 30 |
| 80 coupures à un instant tiré au hasard | aucun moteur photo restant |
| Annulation d'un lot, puis relance | 8 gardées, 22 annulées, puis 30 sur 30 |
| Arrêt du programme d'affichage | la page revient seule |
| 4 tailles de fenêtre, 2 thèmes, plus 200 % | aucun texte coupé |

Pendant le lot de 500, le contrôle complet du dépôt tournait aussi sur la machine.

## Retour arrière
- Agrandissement : la méthode n'est pas encore enregistrée avec chaque résultat. L'ajouter avant d'en changer, sinon un ancien résultat effacé ne se recalculerait plus à l'identique.
- Données : supprimer `%LOCALAPPDATA%\TeraPhotoStudio` remet l'application à neuf, sans toucher aux photos ni aux exports.
- Version : désinstaller garde le catalogue ; réinstaller le retrouve.
