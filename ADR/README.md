# Décisions d'architecture (ADR)

Une ADR consigne une décision, sa raison et la manière de revenir en arrière. Les documents `docs/` sont déjà alignés sur ces décisions.

**Statuts**
- `DÉCIDÉE` : choix pris par l'ingénieur en chef sur délégation du titulaire (24-12-2026). S'applique dès maintenant.
- `À PROUVER` : l'ADR contient une hypothèse technique non encore vérifiée ; la preuve demandée doit être produite en P0. Si elle échoue, appliquer le « retour arrière » et mettre l'ADR à jour.
- `REMPLACÉE` : une ADR plus récente fait foi.

| ADR | Sujet | Statut |
|---|---|---|
| [01](ADR-01-stack.md) | Moteur image en Rust, Python hors produit | DÉCIDÉE · prouvée |
| [02](ADR-02-couleur.md) | Profondeur et espaces couleur | DÉCIDÉE · prouvée |
| [03](ADR-03-formats.md) | Formats et codecs | DÉCIDÉE · prouvée, sauf certains RAW |
| [04](ADR-04-permissions.md) | Isolation des processus et confirmations | DÉCIDÉE · prouvée |
| [05](ADR-05-gpu.md) | Un seul moteur d'inférence, accélération par étages | DÉCIDÉE · prouvée, sauf AMD |
| [06](ADR-06-composition.md) | Composition protégée et raccord visage/fond | DÉCIDÉE · preuve technique ; avis de trois personnes attendu |
| [07](ADR-07-sauvegarde.md) | Migrations et sauvegardes | DÉCIDÉE |
| [08](ADR-08-distribution.md) | Installateur, signature, hébergement | DÉCIDÉE · signature suspendue par l'ADR-25 |
| [09](ADR-09-cloud.md) | Cloud et coûts | DÉCIDÉE |
| [10](ADR-10-increments.md) | Une version installable par phase | DÉCIDÉE |
| [11](ADR-11-droits-modeles.md) | Droits des modèles IA | DÉCIDÉE · modèle d'agrandissement à régler |
| [12](ADR-12-couverture.md) | Couverture des personnes et lots | DÉCIDÉE · prouvée sur des personnes dessinées ; vrais visages à essayer |
| [13](ADR-13-contrats.md) | Contrats : une source unique en Rust | DÉCIDÉE · prouvée |
| [14](ADR-14-version-0.1.md) | Version 0.1 : agrandissement, données, contrôle | DÉCIDÉE · prouvée |
| [15](ADR-15-phototheque-0.2.md) | Version 0.2 : photothèque, tri, réglages, sauvegardes | DÉCIDÉE · prouvée |
| [16](ADR-16-retouche-0.3.md) | Version 0.3 : retouche, recadrage, RAW, nouveaux formats | DÉCIDÉE · prouvée en partie |
| [17](ADR-17-modes-0.4.md) | Version 0.4 : modes Pro et Documentaire | DÉCIDÉE · prouvée, sauf sur de vrais visages |
| [18](ADR-18-modeles-0.5.md) | Version 0.5 : installer un modèle d'IA | DÉCIDÉE · clé de signature à créer |
| [19](ADR-19-agrandissement-0.5.md) | Version 0.5 : agrandir avec un modèle appris | DÉCIDÉE |
| [20](ADR-20-automatisation-0.6.md) | Version 0.6 : assistant, styles, scènes, enchaînements | DÉCIDÉE |
| [23](ADR-23-lots-0.7.md) | Version 0.7 : grands lots, filigranes, planches-contact | DÉCIDÉE |
| [21](ADR-21-services-externes-0.8.md) | Version 0.8 : services externes, extensions, serveurs d'outils | DÉCIDÉE · service à approuver, jamais essayé avec une vraie clé |
| [22](ADR-22-version-candidate-0.9.md) | Version 0.9 : restaurer, mettre à jour, demander de l'aide | DÉCIDÉE · clé à créer, adresse à choisir |
| [24](ADR-24-variantes-et-impression-0.9.md) | Version 0.9 : variantes, légendes, impression | DÉCIDÉE |
| [25](ADR-25-remise-a-une-personne.md) | Une remise gratuite, à une seule personne | DÉCIDÉE · licence Visual Studio à accepter |
| [26](ADR-26-photos-iphone.md) | Lire les photos HEIC des iPhone | DÉCIDÉE · prouvée sur des fichiers calculés ; vraie photo à essayer, accord du titulaire sur les brevets demandé |
