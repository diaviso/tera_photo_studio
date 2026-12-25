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

### 6. Changer de mode
Une seule commande le fait, une photo à la fois. Un import, un preset, une recette collée ou un lot n'y touchent pas.

| Passage | Ce qui se passe |
|---|---|
| vers un mode plus protecteur | aucune question ; la retouche est ramenée aux nouvelles bornes et chaque réglage réduit est annoncé |
| vers un mode moins protecteur | une boîte de Windows, affichée par le cœur, demande l'accord ; la fermer, c'est refuser |
| quitter le Documentaire | la même boîte, puis une étape « variante » : l'étape documentaire reste intacte dans l'historique |

Reprendre une ancienne étape reprend ses réglages, ramenés aux bornes du jour, jamais son mode. Un résultat garde le mode sous lequel il a été fait : s'il est moins protecteur que le mode actuel de la photo, il ne sort pas, même au milieu d'un export.

Le doc 05 demande une nouvelle variante en quittant le Documentaire. Une photo n'a qu'une retouche courante jusqu'en P6 : la variante est donc une étape distincte, pas une seconde retouche à côté de la première.

### 7. En Pro, l'écart sur les personnes est mesuré
Le contrôle exige toujours que le résultat soit, au bit près, la photo retouchée selon sa recette. En Pro, une zone, la netteté ou le défloutage peut toucher une personne. Le cœur compare alors les pixels protégés à la même photo sans rien de local, par carrés de 8 × 8 pixels. Au-delà d'un seuil, le résultat est gardé mais attend l'avis de l'utilisateur.

| Mesure, sur les pixels protégés | Seuil ◆ |
|---|---|
| Écart de couleur moyen des carrés qui changent visiblement (distance OKLab × 100) | 4 |
| Écart de couleur du carré le plus touché | 8 |
| Énergie des détails fins, par rapport à la photo | de 0,80 à 1,25 |

Avis demandés, sur 39 images : 34 livrées avec Windows et cinq de synthèse, **aucun visage réel**.

| Réglage sur toute la zone protégée | Avis demandés |
|---|---|
| Netteté 0,05 ; 0,10 ; 0,15 | 0 ; 14 ; 23 |
| Netteté 0,15 avec un rayon de 3 pixels | 37 |
| Défloutage 0,10 ; 0,20 | 0 ; 14 |
| Zone de + 0,2 ; + 0,25 ; + 0,3 ; + 0,5 EV | 0 ; 7 ; 20 ; 39 |
| Zone de − 0,2 ; − 0,5 EV | 0 ; 38 |
| Zone à la borne : contraste, hautes lumières, ombres, balance, teinte ou saturation | 0 |

Un geste léger ne demande donc rien. À la borne, une zone d'exposition demande presque toujours un avis, la netteté ou le défloutage environ une fois sur deux, les autres réglages de zone jamais à eux seuls. La mesure se refait avec l'essai `measure_what_pro_does_to_a_person`.

### 8. L'avis de l'utilisateur
Accepter se confirme dans une boîte de Windows ; refuser, non. L'avis vaut pour ce résultat exact, reconnu à son empreinte, et pour ce contrôle. Il peut changer : le dernier compte. Il ne rattrape jamais un résultat rejeté. Il ne suffit plus si le mode, les bornes ou les personnes connues ont changé depuis.

### 9. La carte des personnes est élargie avant de servir
Un agrandissement mêle des pixels distants de 3 pixels, une rotation de 3 autres. Sans marge, le bord d'une personne recevait un peu de la retouche du décor : un essai l'a montré. La carte utilisée pour le calcul et pour le contrôle déborde donc de 6 pixels de photo. Celle du catalogue reste telle que le détecteur l'a rendue.

### 10. Un second moteur relit chaque export
Le moteur photo décode aussi le fichier qu'il vient d'écrire. Piégé par une photo, il pourrait mentir deux fois. Un second moteur, qui ne reçoit jamais de photo d'origine, relit donc ce que le premier a écrit. La réponse d'un moteur doit aussi décrire le fichier que le cœur a lu lui-même.

Les pixels ne disent pas tout : un visage peut s'afficher retourné ou d'une autre couleur sans qu'un seul pixel ait changé. Le second moteur rapporte donc aussi ce que le fichier annonce. Un autre format que celui demandé, une orientation, un profil de couleur étranger, une seconde image cachée dans le fichier ou une position GPS qui devait être retirée font refuser l'export.

Coût : un démarrage de programme de plus par export. Dans les essais, l'export entier d'une image de 960 × 640 prend environ 0,1 s, second moteur compris.

### 11. Provenance
Chaque résultat a un rapport : tailles, réglages avec leur classe et leur valeur, valeur reçue par les personnes si elle est plus douce, moteur et empreinte, mode, couverture, verdict, avis. Il ne dit ni nom de fichier, ni dossier, ni place d'une zone, ni empreinte de la photo d'origine ou de la carte des personnes.

À l'export, une option éteinte par défaut l'écrit à côté du fichier : `photo.jpg` s'accompagne de `photo.jpg.provenance.json`. Il porte l'empreinte du fichier qu'il décrit et ne remplace jamais un rapport existant. Il n'est pas signé : il informe, il ne prouve pas.

## Preuves
Faux moteur hostile, jamais livré : `crates/core/tests/hostile.rs` (T08). Modes, avis et bornes : `crates/core/tests/modes.rs` (T25). Provenance : `crates/core/tests/provenance.rs` (T23).

## Ce qui n'est pas prouvé
- Les seuils du mode Pro n'ont pas été mesurés sur de vrais visages.
- Le contrôle part de la photo telle que le moteur l'a décodée. Un moteur faussé dès cette lecture ne serait pas vu ; son programme est vérifié par son empreinte à chaque démarrage et isolé.
- À l'export, le moteur retire aussi le nom du propriétaire et les numéros de série de l'appareil. Leur absence n'est pas revérifiée ; celle de la position GPS l'est.
- Un fichier écrit par un moteur piégé pourrait piéger à son tour celui qui le relit. Rien ne l'exclut, sinon l'isolation et des lecteurs d'images écrits dans un langage sûr.

## Retour arrière
Retirer Pro et Documentaire de la liste des modes proposés : les photos repassent en Strict, plus protecteur que Pro, et leurs retouches sont ramenées à ses bornes.
