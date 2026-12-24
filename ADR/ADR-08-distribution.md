# ADR-08 — Installateur, signature et hébergement
**Statut :** DÉCIDÉE · pays et entité du titulaire à confirmer — 24-12-2026

## Contexte
Sans signature reconnue, Windows affiche un avertissement à l'installation. Le service de signature de Microsoft est réservé aux organisations des États-Unis, du Canada, de l'Union européenne et du Royaume-Uni, et aux développeurs individuels des États-Unis et du Canada. Le kit v1.0 ne disait pas où seraient hébergés mises à jour, catalogue et modèles.

## Décision
- Installateur NSIS par utilisateur, sans droits administrateur.
- Versions internes 0.x : non signées, clairement identifiées, jamais diffusées au public.
- Version 1.0 : signature obligatoire. Service Microsoft si l'entité y a droit, sinon certificat OV d'une autorité classique. L'achat est une décision du titulaire.
- Mises à jour, catalogue et modèles : fichiers statiques signés, sans serveur applicatif. Hébergement par défaut : GitHub Releases. L'adresse est un paramètre de compilation.
- La clé de signature des mises à jour est distincte du certificat Windows, conservée hors du dépôt, avec une copie hors ligne détenue par le titulaire. **Perdre cette clé empêche toute mise à jour future.**

## Conséquences
Le délai d'obtention du certificat est à anticiper : lancer la démarche au plus tard en P5.

## Résultat de E1 (24-12-2026)
Installateur NSIS de 2,4 Mo, construit puis installé sans élévation, sur le compte courant : 4,2 s, puis 2,2 s pour la mise à jour. Démarrage en moins d'une seconde, WebView2 déjà présent. Restent à tester : un compte Windows standard distinct, un ordinateur déconnecté, la désinstallation.

## Preuve attendue
P1 : installation non signée sur un compte standard. P9 : mise à jour falsifiée refusée, retour à la version précédente.

## Retour arrière
L'hébergement se change sans modifier le format des fichiers signés.
