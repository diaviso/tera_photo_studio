# ADR-25 — Une remise gratuite, à une seule personne
**Statut :** DÉCIDÉE · 26-12-2026

## Contexte
Le titulaire a dit à qui l'application est destinée : un ami, à qui il la remet lui-même, sans argent ni commerce. Cet ami s'en servira dans son propre travail. Jusqu'ici, le projet supposait une vente au public.

## Décisions

### 1. Pas de certificat de signature
Un certificat sert à rassurer des inconnus. Ici, le fichier passe de la main à la main. Windows affichera « Éditeur inconnu » : le dossier remis l'explique, et donne l'empreinte du fichier. Remplace, pour cette remise, la signature obligatoire de l'[ADR-08](ADR-08-distribution.md).

### 2. Pas de mise à jour ni de catalogue par Internet
Les deux restent fermés, donc aucune clé n'est à créer. Une nouvelle version se remet comme la première et s'installe par-dessus.

### 3. L'usage professionnel reste permis partout
L'ami travaille avec l'application. Un modèle réservé à un usage non commercial reste donc interdit, comme avant ([ADR-11](ADR-11-droits-modeles.md)). Les modèles livrés sont sous licences MIT et Apache-2.0, qui permettent cet usage et la remise.

### 4. La licence de Microsoft est acceptée
Donner un programme, même gratuitement, c'est le distribuer. Les bibliothèques Visual C++ jointes demandent une licence Visual Studio, et les Build Tools employés ici n'en donnent pas la preuve. L'édition Community est gratuite, et Microsoft la destine aussi aux développeurs individuels. Le titulaire a reçu un résumé de la licence Community 2022 et l'a acceptée le 27-12-2026, comme particulier qui travaille sur sa propre application ([doc 18](../docs/18_SOURCES_LICENCES_ET_DECISIONS.md)).

Cette licence demande aussi que la personne qui reçoit l'application accepte des conditions qui protègent ces fichiers. Le dossier remis contient donc une page « Conditions », et « Commencer ici » dit qu'installer l'application, c'est les accepter. L'installateur lui-même ne les affiche pas encore.

Les textes lus ne disent pas clairement si Community doit aussi être installé sur l'ordinateur. Ce n'est pas un avis juridique.

### 5. L'ordinateur de l'ami sert de premier essai ailleurs
L'application n'a tourné que sur un ordinateur. L'ami commence par quelques copies de photos, avant tout travail pour un client.

## Conséquences
`tools/python/handover.py` prépare le dossier à remettre. La 1.0 n'attend plus que ce qui sert à cet ami ([doc 17](../docs/17_RECETTE_LIVRAISON.md)).

## Retour arrière
Pour une vente ou une diffusion au public, l'ADR-08 s'applique de nouveau en entier : signature, clés, politique de confidentialité relue.
