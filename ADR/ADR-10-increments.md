# ADR-10 — Une version installable par phase
**Statut :** DÉCIDÉE — 24-12-2026

## Contexte
Le kit v1.0 demandait 35 fonctions en une seule livraison. Plusieurs phases exigeaient des tests portant sur des fonctions prévues plus tard (installation, sauvegarde, planche-contact, contrôle d'export). Le premier logiciel utilisable serait arrivé à la toute fin.

## Décision
- Le périmètre 1.0 ne change pas : aucune fonction n'est repoussée à une « version 2 ».
- Chaque phase, de P1 à P9, se termine par une version interne installable (0.1 à 0.9) que le titulaire essaie.
- P1 est une tranche complète mais étroite : importer un JPEG, agrandir, comparer, exporter, avec contrôle d'export et original intact.
- Une fonction peut être livrée par étapes. Le registre distingue `PARTIAL` (étape livrée et testée) de `VERIFIED` (critère complet).
- Une fonction non encore livrée n'apparaît pas dans l'interface.

## Conséquences
Installateur, contrôle d'export et file de travaux sont construits dès P1, donc éprouvés tout au long du projet.

## Preuve attendue
À chaque fin de phase : installateur, compte rendu de tests et liste des limites.

## Retour arrière
Sans objet.
