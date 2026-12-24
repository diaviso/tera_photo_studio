# ADR-04 — Isolation des processus et confirmations
**Statut :** DÉCIDÉE · prouvée le 24-12-2026

## Contexte
Le kit exige que l'IA n'accède ni aux originaux, ni au catalogue, ni au réseau. Un processus Windows ordinaire hérite pourtant de tous les droits de l'utilisateur. De plus, une page web compromise pourrait se faire passer pour un clic de l'utilisateur.

## Décision
1. **Workers :** lancés dans un AppContainer sans capacité réseau, avec accès limité au dossier de travail du job, plus un Job Object pour les limites et l'arrêt.
2. **Si le GPU ne fonctionne pas dans un AppContainer :** jeton restreint, modèles du catalogue signé seulement, et l'interface indique « isolation réseau non garantie ». Ne jamais prétendre le contraire.
3. **Modèles :** données ONNX uniquement, sans opérateur personnalisé.
4. **Confirmations sensibles :** affichées par Rust dans une boîte native, jamais par la page web. Cas concernés : passage d'un mode à un mode moins protecteur, consentement cloud ou dépense, validation finale d'une reconstruction de visage, suppression définitive, installation d'une extension.
5. **Mode Documentaire :** sortie impossible sur une variante existante ; il faut en créer une nouvelle.

## Conséquences
Quelques boîtes natives, réservées aux actions risquées, conformément à AGENTS.md.

## Résultat de E5 (24-12-2026)
Même programme lancé normalement, puis dans un AppContainer sans aucune capacité, avec un Job Object.

| Tentative | Normal | Isolé |
|---|---|---|
| Calculer une image, lire la copie de travail, écrire le résultat | oui | oui |
| Lire un original, le catalogue, un fichier du profil Windows | oui | **refusé** |
| Écrire hors du dossier de travail | oui | **refusé** |
| Joindre Internet ou un service de la machine | oui | **refusé** |
| Calculer sur les GPU NVIDIA et Intel | oui | **oui, à la même vitesse** |

Le point 2 de la décision (repli sans isolation) n'est donc pas nécessaire sur cette machine. Il reste prévu pour d'autres pilotes. Ce test devient un test automatique permanent dès P1.

## Retour arrière
Point 2 ci-dessus.
