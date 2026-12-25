# ADR-23 — Version 0.7 : grands lots, filigranes et planches-contact
**Statut :** DÉCIDÉE · 25-12-2026

## Contexte
La 0.7 doit traiter 500 photos sans surveillance. La [doc 09](../docs/09_AUTOMATISATION.md) demande la pause, la reprise, un essai avant de lancer, plusieurs sorties et un bilan. Les numéros 21 et 22 sont réservés aux versions 0.8 et 0.9, écrites en même temps.

## Décisions

### 1. Une pause attend la fin d'une photo
Suspendre un lot empêche la photo suivante de commencer ; celle qui est en cours se termine. Un export, un import ou une planche s'arrête entre deux fichiers. Suspendre une photo seule arrête son calcul, qui repartira du début. Aucun fichier à moitié écrit ne reste.

La pause est rangée dans le catalogue. Un lot suspendu le reste après une fermeture : il ne repart que si on le demande.

### 2. Passer devant ne coupe rien
Un lot peut passer devant les autres. Le travail en cours finit d'abord.

### 3. L'essai calcule trois vraies photos
« Essayer » lance l'enchaînement sur trois photos du choix. Ce sont de vrais résultats, visibles dans le Studio. Aucun fichier n'est écrit dans le dossier d'export.

### 4. Un filigrane n'est jamais posé sur une personne
Le cœur calcule la place au moment d'écrire, avec les zones protégées du moment. Si une personne s'y trouve, il essaie les autres coins, quand le filigrane le permet. Sinon la photo est refusée, avec la raison. Si les personnes ne sont pas délimitées, toute la photo compte comme une personne : le filigrane n'est possible que sur une marge de papier.

Le filigrane est dessiné par le cœur, sans modèle. Le second moteur relit ensuite le fichier comme n'importe quel export.

### 5. Un cadre exact peut couper ou ajouter du papier
Un format d'impression a ses propres proportions. Le choix est montré : couper les bords, ou garder toute la photo avec des bandes blanches ou noires.

### 6. Le bilan ne dit rien de l'ordinateur
Il donne, photo par photo, l'état, les tailles, le temps, la méthode et le nombre de fichiers. Il ne contient aucun dossier. Dans le tableau, un nom de photo qui ressemble à une formule reste un texte.

### 7. La planche-contact montre la photo d'aujourd'hui
Elle part de la retouche actuelle, en pages A4 à 300 points par pouce. Une photo illisible laisse une case vide et figure au bilan. Après une coupure, les pages déjà écrites ne sont pas refaites.

## Limites
- Un logo est limité à 2048 pixels de côté.
- Une planche-contact est en JPEG, au format A4.
- Les temps mesurés valent pour l'ordinateur de référence.

## Retour arrière
La migration ajoute une colonne et une table. Retirer la pause, les filigranes ou les planches ne touche ni les photos, ni les retouches.
