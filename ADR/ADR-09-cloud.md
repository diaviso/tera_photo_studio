# ADR-09 — Cloud et coûts
**Statut :** DÉCIDÉE — 24-12-2026

## Contexte
En mode Strict, aucun visage ne peut être envoyé : les services en ligne servent donc peu pour les photos de personnes. Ils demandent en revanche des comptes payants et des tests propres à chacun.

## Décision
- Le cloud arrive en P8, après toutes les fonctions locales. Aucune fonction locale n'en dépend.
- Un seul fournisseur est d'abord intégré de bout en bout ; les autres suivent avec le même adaptateur. L'ordre dépend des clés que le titulaire peut fournir.
- Un fournisseur non testé avec une vraie clé reste affiché « non qualifié ».
- Jamais de second envoi après une réponse incertaine : réconciliation d'abord.
- Coût inconnu : autorisation manuelle, image par image, jamais en lot.

## Conséquences
La version 1.0 est complète pour un utilisateur sans aucune clé.

## Preuve attendue
Un traitement réel facturé, une annulation et une réconciliation, avec budget donné par le titulaire.

## Retour arrière
Un interrupteur général « local uniquement », actif par défaut, coupe tous les fournisseurs.
