# ADR-12 — Couverture des personnes et traitement des lots
**Statut :** DÉCIDÉE · À PROUVER en P4 — 24-12-2026

## Contexte
Le kit v1.0 pose à raison que « aucun visage détecté » n'est pas une preuve d'absence. Appliqué tel quel, il imposait une validation manuelle pour chaque photo, y compris les paysages : ingérable pour 500 photos.

## Décision
Chaque photo reçoit un état de couverture.

| État | Condition | Traitement en Strict |
|---|---|---|
| `CONFIRMED` | zones, ou absence de personne, validées par l'utilisateur | IA hors des zones |
| `RELIABLE` | une personne, ou deux bien séparées, chacune avec un visage net (confiance ≥ 0,8) ; 3 détections douteuses au plus, **protégées elles aussi** | IA hors des zones, sans question |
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

## Durcissement du 25-12-2026 : dès deux personnes, l'utilisateur regarde
La première règle acceptait jusqu'à douze visages nets. Essayée sur 92 groupes dessinés avec une personne de dos, elle en disait 10 ou 11 fiables à tort, selon le détecteur de visages. Deux causes : le détecteur de personnes prend deux corps pour un, ou en manque un tout à fait. Rien dans la photo ne le signale. Une règle fondée sur la distance entre les gens en laissait encore 3 ; une limite à deux personnes bien séparées, encore 1 : deux couples serrés, chacun vu comme un seul corps.

Désormais, deux personnes ou plus donnent `UNCERTAIN`. Les zones sont déjà dessinées : il reste à vérifier qu'aucune tête n'a été oubliée, puis à confirmer. C'est un geste de plus dès que l'on est deux, et sans ce geste la photo reste entièrement protégée. La règle pourra s'assouplir quand elle aura été mesurée sur de vrais portraits.

## Premières vraies photos (25-12-2026)
162 photos prêtées par le titulaire pour un essai sur son ordinateur. Seuls des nombres en sont sortis.

| État rendu par l'application | Photos |
|---|---|
| `RELIABLE` | 125 |
| `UNCERTAIN` | 21, dont 9 à plusieurs, 13 avec une personne sans visage net, 10 où aucun visage n'est net |
| `NONE_FOUND` | 16 |

Un second détecteur de visages, BlazeFace, a regardé les mêmes photos : 163 visages nets, dont 3 que YuNet n'avait pas vus. Sur les photos sans personne selon YuNet et YOLOX, il n'a jamais vu de visage net.

**Ce que cela ne prouve pas.** Personne n'a compté les têtes à l'œil : ces nombres disent ce que l'application répond, pas si elle a raison. Selon ces mêmes détecteurs, la plupart n'ont qu'une personne. Enfants, voiles, profils et dos ne sont pas comptés à part. La preuve ci-dessous reste due.

## Preuve attendue en P4
Sur le corpus de portraits : zéro photo contenant une personne classée `RELIABLE` avec un visage oublié. Taux de `UNCERTAIN` publié séparément.

## Retour arrière
Supprimer `RELIABLE` : seule une confirmation humaine autorise l'IA.
