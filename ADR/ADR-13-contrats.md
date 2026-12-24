# ADR-13 — Contrats : une source unique en Rust
**Statut :** DÉCIDÉE · prouvée le 24-12-2026

## Contexte
La fenêtre (TypeScript), le cœur et les workers (Rust) échangent des messages. Le même message décrit à plusieurs endroits finit par diverger, et une vérification oubliée devient une faille.

## Options
1. Écrire les schémas JSON à la main et en tirer les types des deux langages.
2. Écrire les types Rust et en tirer les schémas, puis le TypeScript.

## Décision
Option 2. Le cœur Rust fait autorité sur la sécurité : ses types sont la source. Chaîne : types Rust, schémas JSON 2020-12, types TypeScript.

- Toute donnée externe entre par une seule fonction, `decode` : taille, JSON, schéma, puis règles entre champs.
- Un champ inconnu est refusé partout. Une erreur ne recopie jamais la valeur reçue.
- Les commandes des phases suivantes sont listées avec leur phase, sans contrat : les écrire maintenant serait les inventer. Une commande sans contrat est refusée.
- Les exemples des documents 06, 09, 10 et 11 sont lus par les tests.

## Ce que ce travail a corrigé dans le kit
- Tauri refuse le point dans un nom d'événement : canal unique `tp:event`.
- Aucun nœud ne fournissait le masque attendu par MASK_EDIT et REMOVE : INPUT le fournit.
- Les sorties de BRANCH ne menaient nulle part : port facultatif `when`.
- Le rendu demandé n'avait ni qualité, ni espace couleur, ni choix sur la position GPS.
- La référence de protection pouvait descendre d'une image produite par IA : le graphe est maintenant refusé.

## Conséquences
Modifier un contrat : changer le type Rust, lancer `scripts/generate.ps1`, ajouter un exemple valide et un refus.

## Preuve
`cargo test -p tp-protocol` : 22 commandes, 9 événements et les messages des workers acceptés ; 66 messages fautifs refusés pour la bonne raison ; champ inconnu et mauvais type essayés à chaque emplacement de chaque exemple. Les mêmes exemples passent le compilateur TypeScript.

## Retour arrière
Les schémas générés sont des fichiers ordinaires : ils peuvent devenir la source si le cœur change de langage.
