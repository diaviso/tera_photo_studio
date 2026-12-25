# ADR-12 — Couverture des personnes et traitement des lots
**Statut :** DÉCIDÉE · À PROUVER en P4 — 24-12-2026

## Contexte
Le kit v1.0 pose à raison que « aucun visage détecté » n'est pas une preuve d'absence. Appliqué tel quel, il imposait une validation manuelle pour chaque photo, y compris les paysages : ingérable pour 500 photos.

## Décision
Chaque photo reçoit un état de couverture.

| État | Condition | Traitement en Strict |
|---|---|---|
| `CONFIRMED` | zones, ou absence de personne, validées par l'utilisateur | IA hors des zones |
| `RELIABLE` | chaque personne trouvée a un visage net (confiance ≥ 0,8) ; 12 visages au plus ; 3 détections douteuses au plus, **protégées elles aussi** | IA hors des zones, sans question |
| `NONE_FOUND` | rien trouvé par deux détecteurs indépendants (visage et personne) à seuil bas | classique complet tant que non confirmé ; confirmation groupée proposée |
| `UNCERTAIN` | tout autre cas, y compris détecteur en panne | classique complet |

- **« Classique complet »** : aucune IA ne touche l'image. Le contrôle passe automatiquement, sans revue, avec la mention « Traité en classique : protection complète ».
- **Confirmation groupée** : avant un lot, une page montre toutes les photos `NONE_FOUND` en grandes vignettes. L'utilisateur retire celles qui contiennent une personne et confirme les autres en une fois. S'il ne fait rien, le lot continue en classique.
- La file de revue ne reçoit que les cas où une décision est réellement utile.

## Conséquences
Un lot de 500 photos peut toujours aller au bout sans intervention. L'IA ne s'ajoute que là où la situation est claire.

## Premier essai (24-12-2026)
Deux détecteurs, YuNet (visages) et YOLOX (personnes), sur 26 photos. Les 8 photos de foule ou de grand groupe sont toutes écartées de l'IA. Sur une remise de diplômes vue d'en haut, la détection sûre ne trouve que 40 visages parmi des centaines : un seul détecteur aurait été dangereux. 16 photos simples sont `RELIABLE`, sans personne oubliée constatée à l'œil. L'échantillon est trop petit pour conclure.

## Précision du 25-12-2026 : second regard sur les visages douteux
À seuil bas, le détecteur de visages prenait des feuilles, des étiquettes et des reflets pour des visages : sur dix vraies photos sans personne, aucune n'était `NONE_FOUND`. Chaque visage douteux est donc regardé une seconde fois, de près, sous huit angles et trois cadrages. Il compte s'il est revu sous trois vues au moins, ou une seule fois à 0,7 ou plus ; au-dessous de 12 pixels, une vue suffit s'il était déjà vu à 0,5. Sinon il ne compte plus parmi les détections douteuses, **mais sa zone reste protégée**. Une panne pendant ce regard ne retire rien.

Mesuré sur 120 têtes dessinées, posées dans de vraies photos, et 126 petites têtes en conditions dures : aucune de plus n'est perdue. Aucun vrai visage n'a encore été essayé.

## Preuve attendue en P4
Sur le corpus de portraits : zéro photo contenant une personne classée `RELIABLE` avec un visage oublié. Taux de `UNCERTAIN` publié séparément.

## Retour arrière
Supprimer `RELIABLE` : seule une confirmation humaine autorise l'IA.
