# ADR-07 — Migrations et sauvegardes
**Statut :** DÉCIDÉE — 24-12-2026

## Contexte
Le kit v1.0 plaçait la sauvegarde en fin de projet, alors que des versions utilisables existeront bien avant.

## Décision
- Sauvegarde automatique du catalogue dès P2, par l'API de sauvegarde en ligne de SQLite, avant chaque migration et une fois par jour d'utilisation. Sept copies conservées par défaut.
- Migrations sur une copie, puis contrôle d'intégrité, puis bascule. L'ancien fichier reste disponible.
- Aucune rétrogradation de schéma : une version plus ancienne refuse d'ouvrir un catalogue plus récent et propose la sauvegarde.
- La restauration s'effectue dans un nouveau dossier, après simulation. Assistant complet en P9.

## Conséquences
Espace disque supplémentaire faible, les photos n'étant pas dans le catalogue.

## Preuve attendue
Coupure forcée pendant une migration et pendant une sauvegarde : le catalogue précédent s'ouvre.

## Retour arrière
Sans objet : comportement de sûreté minimal.
