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

Sur la puce Intel de cet ordinateur, ouvrir le modèle ne se terminait jamais. La cause est la « fusion du graphe » de DirectML : sans elle, la puce répond en moins d'une seconde. Elle est donc désactivée partout ; sur NVIDIA, 30 tuiles passent de 1,16 à 1,19 seconde.

`DirectML.dll` 1.15.4 est livrée avec l'application. Celle de Windows, plus ancienne, n'est jamais employée.

### 6. Grandes photos et facteurs quelconques
La photo est lue par rangées de tuiles ; aucune des deux images n'est entière en mémoire. Un facteur qui n'est ni 2 ni 4 passe par le modèle juste au-dessus, puis par un redimensionnement classique. Au-delà de 4, la méthode classique finit.

## Mesures
Ordinateur d'essai : Core Ultra 9 275HX, 32 Go, NVIDIA RTX 5060 Laptop. Scènes dessinées. Durée du modèle seul, sans la préparation (3 à 5 secondes avec la puce, moins de 0,2 sans).

| Photo | Agrandissement | NVIDIA | Processeur, 6 fils |
|---|---|---:|---:|
| 2 millions de pixels | ×2 | 0,8 s · 1,0 Go | 5,4 s · 0,15 Go |
| 12 millions | ×2 | 4,3 s · 1,2 Go | 30 s · 0,24 Go |
| 24 millions | ×2 | 8,7 s · 1,3 Go | non mesuré |
| 2 millions | ×4 | 2,1 s · 1,4 Go | non mesuré |
| 12 millions | ×4 | 11,8 s · 1,7 Go | non mesuré |

La mémoire est celle de l'ordinateur prise par le moteur ; celle de la carte n'est pas mesurée.

| Vérifié | Résultat |
|---|---|
| Ce que le modèle regarde autour d'un point | 18 pixels, ×2 et ×4 ; les tuiles débordent de 20 |
| Écart entre découpages différents | 0, avec un modèle d'essai qui regarde aussi à 18 pixels |
| Écart entre NVIDIA et processeur | 0,0003 au pire, sur une échelle de 0 à 255 |
| Même demande deux fois | même image, au bit près |
| Arrêt demandé en route | 0,06 seconde |
| Personne sur la scène dessinée | 80 900 pixels identiques à la méthode classique, au bit près, dans le fichier exporté |
| Raccord sur cette scène | 1,18 avec le dosage de 0,7, sans réduction |
| Moteur arrêté de force en route | tout refait sur le processeur, raison notée |

**Écart avec la photo.** C'est la moyenne, par carrés de 16 pixels, entre l'image du modèle et la référence ; 0 est la même image, 1 va du noir au blanc.

| Scènes | Moyenne | Carré le plus éloigné |
|---|---|---|
| Sept images proches d'une photo, dont bruit et JPEG | 0,0014 à 0,0064 | 0,017 au plus |
| Mires de traits et damiers d'un pixel | 0,048 à 0,064 | jusqu'à 0,21 |
| Dégradé très coloré | 0,013 à 0,029 | 0,036 |
| Image d'essai décalée de 16 pixels | 0,015 | 0,071 |

Au-delà de 0,01 en moyenne ou de 0,04 pour un carré ◆, l'image du modèle est écartée et la méthode classique reste. Les mires et le dégradé le sont donc : le modèle y change nettement les tons.

## Ce qui n'est pas prouvé
- **Aucune conclusion sur la qualité.** Les mesures ci-dessus viennent de scènes dessinées. De vraies photos ont montré que la chaîne tient (ci-dessous), pas que le résultat est beau. L'avis de trois personnes de l'ADR-06 reste attendu.
- L'auteur dit que le modèle ne nettoie pas les défauts d'un JPEG. Il peut les accentuer ; ce n'est pas mesuré.
- Les deux limites d'écart sont réglées sur des dessins. Sur de vraies photos, elles n'ont écarté qu'une image sur 122.
- Un seul ordinateur. Aucune puce AMD. La puce Intel a répondu à la tuile d'essai, mais n'a pas agrandi de photo entière.

## Essai sur de vraies photos
Le 26 décembre 2026, avec l'accord du titulaire, 162 copies de ses photos ont suivi toute la chaîne : import, recherche des personnes, agrandissement par deux avec l'IA. Personne ne les a regardées, seuls des nombres ont été gardés, et les copies ont été effacées.

| Résultat | Photos |
|---|---|
| Agrandies avec le détail de l'IA | 121 |
| Agrandies par la méthode classique, parce que les personnes ne sont pas localisées avec certitude | 20 |
| Agrandie par la méthode classique, l'image du modèle s'écartant trop (0,045 pour un carré, limite 0,04) | 1 |
| Trop grandes pour cet essai, non agrandies | 20 |

Aucune panne. La part de l'IA dans le détail va de 56 à 80 %, 56 % le plus souvent. Recherche des personnes : 125 photos sûres, 21 incertaines, 16 sans personne trouvée.

## Retour arrière
Enlever les fichiers du modèle suffit : tout revient à la méthode classique, avec sa raison.
