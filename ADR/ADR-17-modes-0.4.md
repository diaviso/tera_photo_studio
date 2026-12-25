# ADR-17 — Version 0.4 : modes Pro et Documentaire
**Statut :** DÉCIDÉE · 25-12-2026

## Contexte
Jusqu'à la 0.3, un seul mode existe : Strict. Le [doc 05](../docs/05_IDENTITYLOCK.md) en prévoit trois autres. Pro et Documentaire n'ont pas besoin d'IA et arrivent en 0.4. Restauration en demande une et reste refusée. Le mode Strict et ses bornes ne changent pas.

## Décisions

### 1. Une table par mode, choisie par le cœur
Le mode vient de la photo, jamais de la demande. La couverture et la présence d'un masque vérifié disent quels pixels sont protégés. Dans le doute, c'est toute la photo. Le [doc 19](../docs/19_MATRICE_OPERATIONS.md) donne les tables ; un essai vérifie chaque case et chaque borne.

### 2. Bornes ajoutées
Le doc 19 disait « bornée » sans chiffre pour deux lignes du mode Pro.

| Réglage en Pro, sur une zone protégée | Borne ◆ | Raison |
|---|---|---|
| Débruitage, lumière et couleur | 0,50 et 0,80 | entre le Strict (0,35 et 0,60) et le maximum ; l'écart est plus petit que celui que le doc 19 accepte pour l'anti-blocs |
| Zone locale | ± 0,5 EV, contraste ± 15, hautes lumières et ombres ± 30, balance, teinte et saturation ± 10 | jamais plus fort qu'une correction Documentaire de la photo entière ; de quoi éclaircir un visage, pas le remodeler |

En Documentaire, la teinte (± 16) et les courbes (0,075) reprennent le rapport entre 800 K et 1500 K, puis la moitié du Strict. Hors des personnes, le Pro garde 0,20 en netteté et 0,30 en défloutage : le doc 19 ouvrait tout le domaine, mais la fiabilité du masque n'est pas encore mesurée.

### 3. Des zones superposées ne s'ajoutent pas
Seize zones de 0,5 EV au même endroit donneraient 8 EV. En Pro, leur total est ramené à la borne d'une seule zone et l'écart est annoncé. Une grille grossière suffit pour cela ; le contrôle final mesure chaque pixel.

### 4. Sur les personnes, une recette plus douce
Avec un masque, la retouche va plus loin autour des personnes que sur elles. Le cœur calcule donc deux recettes : celle demandée, et la même ramenée aux bornes de la zone protégée. En Strict, la seconde n'a ni netteté, ni défloutage, ni zone. En Pro, elle garde ce que la zone protégée permet. Il n'y a ainsi aucun saut : un curseur poussé plus loin ne retire rien à un visage.

### 5. Le Documentaire refuse, il ne corrige pas
Un réglage trop fort est ramené à la borne et annoncé, comme en Strict. Une opération interdite est refusée avec sa raison, et rien n'est enregistré.

## Retour arrière
Retirer Pro et Documentaire de la liste des modes proposés : les photos repassent en Strict, plus protecteur que Pro, et leurs retouches sont ramenées à ses bornes.
