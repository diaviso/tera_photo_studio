# ADR-19 — Version 0.5 : agrandir avec un modèle appris
**Statut :** DÉCIDÉE · 25-12-2026

## Contexte
L'[ADR-06](ADR-06-composition.md) dit comment mêler un détail appris au décor sans toucher aux personnes. L'[ADR-05](ADR-05-gpu.md) choisit ONNX Runtime, l'[ADR-12](ADR-12-couverture.md) dit quand une photo peut en profiter. Cet ADR note ce qui a été fait et mesuré.

## Décisions

### 1. Le modèle : PULSE, en classe D
Deux fichiers ONNX de 1,4 Mo, ×2 et ×4, sous licence MIT, pris au dépôt de leur auteur à la révision `2a9a259`. Leur empreinte est fixée dans le programme ; aucun autre fichier n'est chargé.

La recette publiée ne contient qu'une perte de type L1, ce qui irait en classe C. Mais la fiche d'origine dit que l'entraînement est parti d'un autre modèle de l'auteur, qui n'est pas publié. Le [doc 19](../docs/19_MATRICE_OPERATIONS.md) met en classe D tout modèle dont l'entraînement n'est pas établi. Conséquence : le rapport de provenance dit toujours que du détail a pu être inventé.

### 2. Le modèle ne voit jamais une personne protégée
Avant de lui donner la photo, le moteur photo remplace chaque zone protégée par une continuation du décor voisin. Deux photos qui ne diffèrent que sur la personne lui donnent la même image, au bit près.

### 3. Qui fait quoi
| Étape | Qui |
|---|---|
| Dire si la photo y a droit, choisir le modèle, vérifier son fichier | le cœur |
| Développer la photo et cacher les personnes | moteur photo |
| Agrandir, par tuiles | moteur d'analyse, isolé et sans réseau |
| Doser et composer | moteur photo |
| Refaire la référence et la composition, puis comparer chaque pixel | `export_guard`, dans le cœur |

Le contrôle a deux parties. La première compare les personnes du résultat à la référence du cœur, sans aucun calcul de la composition. La seconde rejoue la composition avec le dosage annoncé et exige les mêmes valeurs partout ailleurs. Elles partagent avec le moteur photo la bibliothèque `tp-enhance`, donc aussi ses erreurs éventuelles ; la première n'en emploie que la limite de la zone.

### 4. Quand la méthode classique reste seule
| Situation | Ce qui se passe |
|---|---|
| Personnes non connues avec certitude | méthode classique, avec sa raison |
| Modèle absent ou abîmé, moteur en panne | idem |
| Image apprise trop différente de la photo, ou raccord impossible | idem |
| Mode Documentaire | refusé, au plan et au calcul |

La raison est annoncée avant de lancer quand elle est déjà connue, et toujours notée dans le contrôle et le rapport.

### 5. La puce graphique
Chaque puce est essayée sur une tuile et comparée au processeur avant de servir. Une puce bloquée est abandonnée après 15 secondes. Si elle tombe en panne en route, l'image commencée est effacée et tout est refait sur le processeur : aucune image ne vient de deux puces. Le rapport dit laquelle a servi, et pourquoi si ce n'est pas la puce graphique.

@PUCE@

### 6. Grandes photos et facteurs quelconques
La photo est lue par rangées de tuiles ; aucune des deux images n'est entière en mémoire. Un facteur qui n'est ni 2 ni 4 passe par le modèle juste au-dessus, puis par un redimensionnement classique. Au-delà de 4, la méthode classique finit.

## Mesures
@MESURES@

## Ce qui n'est pas prouvé
- **Aucune conclusion sur la qualité.** Tout est mesuré sur des scènes dessinées, sans visage réel ni vraie photo. L'avis de trois personnes de l'ADR-06 reste attendu.
- L'auteur dit que le modèle ne nettoie pas les défauts d'un JPEG. Il peut les accentuer ; ce n'est pas mesuré.
- Un seul ordinateur. Aucune puce AMD.

## Retour arrière
Enlever les fichiers du modèle suffit : tout revient à la méthode classique, avec sa raison.
