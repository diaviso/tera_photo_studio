# ADR-20 — Version 0.6 : assistant, styles, scènes et enchaînements
**Statut :** DÉCIDÉE · 25-12-2026

## Contexte
La 0.6 laisse le logiciel proposer. Les [docs 09](../docs/09_AUTOMATISATION.md) et [10](../docs/10_PRESETS_ET_COLORIMETRIE.md) demandent un assistant explicable, des styles, des séries accordées et un éditeur d'enchaînements. Rien de tout cela ne demande un modèle d'IA payant, ni Internet.

## Décisions

### 1. L'assistant mesure, dit et propose
Il part de mesures de l'image : lumière, blancs brûlés, noirs bouchés, dominante, bruit, netteté. Chaque proposition dit ce qui a été mesuré et ce qu'elle réglerait. Il n'applique rien tout seul : un clic applique, un second retire. Quand une mesure manque, il le dit au lieu de deviner.

### 2. Un style part toujours des réglages d'avant lui
Essayer trois styles de suite ne les additionne pas. La politique de protection passe après le style, et ce qu'elle réduit est annoncé.

### 3. Une scène, c'est un moment, un appareil et une couleur
Deux photos vont ensemble si elles sont proches dans le temps, viennent du même appareil et ont des couleurs voisines. Aucun visage n'entre dans ce calcul. L'utilisateur sépare, réunit, choisit la photo de référence. L'accord ne touche que la lumière et la balance, photo par photo : il n'y a pas de moyenne.

### 4. Un enchaînement est un dessin contrôlé par le cœur
L'écran « Automatiser » dessine, le cœur juge. Il refuse un graphe qui tourne en rond, qui écrit un fichier sans contrôle, ou dont le contrôle se comparerait à une image faite par IA. Les étapes qui ne servent à rien sont refusées aussi.

L'ordre est fixe : ouvrir, corriger, agrandir, détails par IA, contrôler, écrire. Un ordre libre donnerait des images que le moteur ne sait pas refaire à l'identique.

### 5. Chaque enregistrement crée une version
Une version ne change plus. Un travail garde la sienne : modifier un enchaînement pendant qu'il sert ne change pas ce qui est en cours.

### 6. Une commande rapide ouvre, elle ne lance pas
`/4KUpgrade` montre l'enchaînement et ce qu'il ferait sur les photos choisies. Lancer reste un geste à part.

### 7. L'essai ne promet rien
« Essayer » relit les mesures de chaque photo et dit, étape par étape : agit, laissée de côté, indisponible, peut demander un avis. Il ne calcule pas d'image et n'annonce pas de résultat.

## Limites
- Les seuils de l'assistant sont réglés sur des images calculées, pas sur un vrai fonds de photos.
- Un fichier `.teraflow` qui se sert d'un style personnel n'emporte pas ce style.

## Retour arrière
L'assistant, les scènes et les enchaînements ne changent pas la façon dont une photo est calculée : ils écrivent une recette ordinaire. Les retirer ne perd aucune retouche.
