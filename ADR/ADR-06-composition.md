# ADR-06 — Composition protégée et raccord visage/fond
**Statut :** DÉCIDÉE · preuve technique obtenue le 24-12-2026 ; avis de trois personnes attendu

## Contexte
En mode Strict, le fond peut être agrandi par l'IA et le visage non. Sans précaution, le visage paraît flou à côté d'un fond très détaillé, ou garde son grain devant un fond lisse. L'image semblerait truquée, et ce serait un échec du produit même si la règle d'identité est respectée.

## Options
1. Laisser l'écart visible.
2. Autoriser l'IA sur les visages : contraire à la promesse du produit.
3. **Rapprocher le fond du visage.**

## Décision
Option 3, en quatre mesures.
1. **Débruitage et anti-blocs classiques uniformes** : autorisés en Strict s'ils sont non appris, identiques sur toute l'image et bornés (doc 19). Ils font partie de la référence B.
2. **Détail IA dosé** : fond final = B + α × (C − B), avec α entre 0 et 1. Valeur de départ 0,7 dès qu'une zone protégée existe (0,5 avant essai), 1 sinon ; réduite automatiquement tant que le raccord est hors cible.
3. **Transition progressive** : α monte de 0 au bord du masque à sa valeur cible sur une bande proportionnelle à la taille de la tête (départ : 50 % de la hauteur du masque).
4. **Grain accordé** : grain de luminance déterministe ajouté au fond pour approcher celui de la zone protégée. Rien n'est ajouté au visage.

**Contrôle « raccord »** : on compare l'énergie des détails fins juste à l'extérieur et à l'intérieur du masque, rapportée au même rapport dans B. Cible : entre 0,80 et 1,25. Au-dessus, le fond est trop net ; au-dessous, trop lisse (cas de la nuit). Hors cible, α est réduit ; à α = 0, le résultat est l'agrandissement classique, toujours valable.

**Qui fait quoi :** le worker image compose ; la bibliothèque `export_guard`, dans le cœur Rust, relit B, le masque et le résultat au format interne et vérifie l'égalité de la zone protégée. Celui qui compose ne valide pas son propre travail.

**Un contrôle par fichier exporté :** chaque taille, format ou filigrane produit un « rendu » distinct avec sa propre référence et son propre verdict. Après un redimensionnement, l'image est recomposée avec la référence à la nouvelle taille, sinon le fond déborderait sur le bord du visage (doc 05, étape 5).

## Conséquences
Le gain de l'IA est volontairement plus discret sur les portraits. C'est le prix d'une image crédible.

## Résultat de E6 (24-12-2026)
Prototype sur 25 photos du domaine public (portraits, groupes, foules, images anciennes), dont 9 rejouées en nuit simulée : 34 cas. Réduction à 640 px, bruit et compression ajoutés, puis agrandissement ×4 avec Real-ESRGAN compact.

| Réglage | Raccord médian | Extrêmes | Cas dans la cible |
|---|---|---|---|
| IA sans précaution | 1,92 | 0,24 à 2,70 | **0 sur 34** |
| Dosage 0,5, transition, grain | 1,10 | 0,85 à 1,28 | 32 sur 34 |
| Dosage 0,7, transition, grain | 1,16 | 0,80 à 1,43 | 27 sur 34, avant réduction automatique |
| Dosage 1, transition, grain | 1,28 | 0,72 à 1,69 | 12 sur 34 |

- L'égalité exacte de la zone protégée est vérifiée dans chaque cas.
- À l'œil, l'IA sans précaution produit un décor lisse et découpé autour d'un visage doux. Avec dosage, aucun raccord n'a été vu sur les 7 cas examinés de près, par l'ingénieur seul.
- Limite : tout près du visage, le gain par rapport à l'agrandissement classique est faible. Il augmente en s'éloignant.
- Vitesse indicative de l'IA : 0,3 à 0,8 s par image sur la RTX 5060, 4 à 8 s sur processeur chargé.

## Preuve encore attendue
Avis de trois personnes, à 100 %, sur des photos du titulaire (H3).

## Retour arrière
Si le raccord reste visible, Strict passe toute photo de personne en agrandissement classique complet.
