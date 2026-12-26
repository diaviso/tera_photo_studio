# ADR-22 — Version 0.9 : restaurer, mettre à jour, demander de l'aide
**Statut :** DÉCIDÉE · 25-12-2026 · clé de signature à créer, adresse à choisir

## Contexte
La 0.9 est la version candidate : tout ce qui protège l'utilisateur quand quelque chose tourne mal doit s'y trouver. Remettre une sauvegarde se faisait à la main, il n'y avait pas de mise à jour, et rien n'aidait à décrire une panne.

## Décisions

### 1. Remettre une sauvegarde se fait à l'ouverture suivante, par des changements de nom
L'utilisateur vérifie une copie, lit ce qu'elle contient et ce qu'il perdrait, puis accepte dans une boîte de Windows. L'application prépare la copie à côté du catalogue, la met au niveau de la version, la contrôle, puis se rouvre. Trois changements de nom suffisent alors à la mettre en place. Windows fait un changement de nom en entier ou pas du tout : après une coupure, l'ouverture suivante reprend où il faut.

Le catalogue remplacé devient lui-même une sauvegarde. Aucune photo n'est lue ni écrite. Une copie abîmée ou faite par une version plus récente est refusée sans rien changer. Si le catalogue ne s'ouvre plus du tout, l'application le propose dès le démarrage.

### 2. Une copie ne ramène pas le passé de l'ordinateur
Restent ceux d'aujourd'hui : dossier de travail, modèles installés, connexion aux services externes, accords, dépenses et budget, extensions. Une sauvegarde ne doit ni rétablir un accord retiré, ni faire oublier une dépense. Si le catalogue remplacé est illisible, les services externes se referment. Les travaux inachevés de la copie sont annulés : aucun fichier ne doit sortir sans qu'on le demande.

### 3. Une mise à jour est une annonce signée et un installateur
L'annonce (`.teramaj`) dit la version, la taille et l'empreinte de l'installateur. Elle est signée par une clé Ed25519 propre aux mises à jour : ni celle des modèles ([ADR-18](ADR-18-modeles-0.5.md)), ni le certificat de Windows ([ADR-08](ADR-08-distribution.md)). Perdre l'une ne compromet pas les autres.

Rien n'est lancé sans, dans l'ordre : signature juste, version plus récente, annonce pas plus ancienne que la dernière reçue, accord dans une boîte de Windows, empreinte relue, catalogue sauvegardé. Les travaux en cours sont annoncés dans la question ; ils reprennent après.

Le module de mise à jour de Tauri n'est pas utilisé : il ne garde pas l'installateur précédent, ne lit pas un fichier local et demande une adresse.

### 4. Aucune adresse, aucune clé tant qu'elles n'existent pas
`TP_UPDATE_KEY` et `TP_UPDATE_URL` se fixent à la construction. Sans clé, l'écran dit que les mises à jour ne sont pas ouvertes et n'affiche aucun bouton. Avec une clé mais sans adresse, seul un fichier signé peut servir. L'application ne cherche jamais d'elle-même.

### 5. On peut revenir en arrière, une version à la fois
L'installateur de la version en service et celui d'avant sont gardés. Une version plus ancienne n'est jamais proposée comme une mise à jour : revenir est un geste à part. Si l'ancienne version ne lit pas le catalogue actuel, il faut une sauvegarde de son époque ; sans elle, le retour est refusé.

### 6. Le diagnostic se relit avant de sortir
C'est un texte : versions, matériel, réglages, nombres, codes d'erreur. L'utilisateur le lit, puis enregistre exactement ce qu'il a lu. Seuls des mots connus de l'application y entrent ; tout le reste est remplacé. Rien n'est envoyé.

### 7. Les réglages ajoutés ont un effet
Taille du texte, raccourcis d'une seule touche, carte graphique ou processeur, mémoire du moteur. Les fils de calcul, la simultanéité et l'économie de batterie, prévus par le [doc 03](../docs/03_ECRANS_ET_UX.md), ne sont pas ajoutés : l'application les règle seule et un curseur sans effet mesuré tromperait.

### 8. Désinstaller garde les données
La case « Supprimer les données de l'application » n'est pas cochée. Cochée, elle efface le catalogue, **ses sauvegardes gardées sur ce PC**, les images de travail et les clés des services externes gardées par Windows. Jamais les photos, ni les exports, ni les sauvegardes faites ailleurs.

## Limites
- La réception d'une mise à jour n'affiche pas son avancement.
- Le premier retour en arrière n'est possible que si l'installateur de la version précédente a été gardé : l'utilisateur peut le confier à l'application en choisissant son fichier `.teramaj`.
- Une sauvegarde peut citer un style venu d'une extension retirée depuis.

## Retour arrière
Retirer la clé à la construction ferme les mises à jour. La restauration n'ajoute aucune table : l'ancienne méthode à la main du [guide](../GUIDE_TITULAIRE.md) marche toujours.
