# ADR-18 — Version 0.5 : installer un modèle d'IA
**Statut :** DÉCIDÉE · 25-12-2026

## Contexte
La 0.5 ajoute des modèles que l'utilisateur installe lui-même. C'est la première fois que l'application se connecte à Internet. Un modèle peut être faux, abîmé, interdit de vente ou piégé : rien ne sert avant d'avoir été vérifié puis essayé.

## Décisions

### 1. Un catalogue livré dans l'application, et signé
Le fichier [`models/catalogue.json`](../models/catalogue.json) est incorporé au programme. L'application ne va chercher aucune liste sur Internet : un nouveau catalogue arrive avec une nouvelle version. La signature (Ed25519) se vérifie sur l'ordinateur, avec une clé publique incorporée elle aussi.

Un catalogue est refusé en entier s'il n'est pas signé, s'il a changé d'un seul octet, ou s'il est plus ancien que le dernier accepté sur cet ordinateur. Même bien signé, il doit suivre nos règles : manifeste complet, licence connue qui permet la vente et la redistribution, site autorisé, fichier de 512 Mo au plus, aucune action sur les zones protégées.

### 2. La clé de signature appartient au titulaire
**Elle n'existe pas encore.** Le catalogue livré n'est donc pas signé : l'application le dit et n'installe rien depuis Internet. L'import d'un fichier reste possible.

| Étape, dans le dossier du projet | Commande |
|---|---|
| Créer la clé, une seule fois, hors du projet | `cargo run -p tp-core --example catalogue -- cle <dossier>` |
| Signer après chaque changement du catalogue | `cargo run -p tp-core --example catalogue -- signer <dossier de la clé> models` |
| Vérifier | `cargo run -p tp-core --example catalogue -- verifier models` |

`catalogue.key` est secrète : elle reste sur une clé USB rangée, avec une copie ailleurs. Perdue, il faut publier une version avec une nouvelle clé ; volée, aussi. `catalogue.pub` et `catalogue.sig` vont dans Git. Pour un essai, `TP_CATALOG_DIR` désigne à la construction un autre dossier, avec une clé d'essai qui n'entre jamais dans Git.

### 3. Aucune connexion sans un oui
Voir le catalogue et le détail d'un modèle ne demande rien à Internet. Installer ouvre une boîte de Windows, affichée par le cœur : nom, auteur, licence, site, taille. Reprendre une installation est aussi un geste de l'utilisateur. Rouvrir l'application ne reprend aucun téléchargement.

### 4. Windows fait la connexion, le cœur la contrôle
| Choix | Raison |
|---|---|
| WinHTTP, la bibliothèque réseau de Windows | aucune licence ni bibliothèque à ajouter ; certificats, mandataire et mises à jour de sécurité sont ceux de l'ordinateur |
| `ring` pour la signature | bibliothèque reconnue, licence Apache-2.0 et ISC ; seule addition au programme |

HTTPS seulement, TLS 1.2 ou 1.3. Le nom annoncé au site est « TeraPhoto », sans version ni information sur l'ordinateur ; aucun témoin (cookie) n'est gardé. Un téléchargement commence sur `huggingface.co`. Il peut être renvoyé cinq fois au plus, et seulement vers ce site ou ses serveurs de fichiers (`*.hf.co`).

Le [doc 12](../docs/12_SECURITE_CONFIDENTIALITE.md) prévoit aussi un filtre d'adresses IP. Il n'est pas fait ici : derrière le mandataire d'une entreprise, l'adresse est normalement privée. La liste de sites, le certificat et l'empreinte couvrent déjà ce risque : un faux serveur n'a pas le certificat, et un faux fichier n'a pas l'empreinte.

### 5. Le chemin d'un fichier
1. Reçu dans un dossier d'attente. Coupé, il reprend où il s'était arrêté si le site prouve que c'est le même fichier ; sinon il recommence. Un octet de trop l'arrête.
2. Taille, puis empreinte SHA-256.
3. Lecture de son contenu sans l'exécuter : opérateurs standard seulement, aucune donnée hors du fichier, une image en entrée et une en sortie.
4. Essai dans le moteur isolé, deux fois sur un carré de synthèse. Il doit rendre une image de la taille annoncée, sans valeur folle, deux fois identique, et encore reconnaissable (écart moyen de 0,1 au plus ◆).
5. Mise en place d'un seul geste. Coupée au milieu, elle se termine à l'ouverture suivante, sans Internet.

Un essai manqué met le modèle à l'écart : il est montré avec sa raison et ne sert jamais. La version en service ne change que si la nouvelle réussit. La précédente est gardée ; enlever la version en service la remet.

### 6. Prêter un modèle à un travail
Le cœur a une seule porte, `lend_model` : elle revérifie l'empreinte et rend un fichier tenu ouvert en lecture. Tant que le prêt dure, ni l'application ni un autre programme ne peut le modifier ou l'effacer. Un fichier abîmé est mis à l'écart à ce moment, et la version précédente reprend sa place.

### 7. Importer un fichier
Seulement `.onnx`, copié et jamais modifié. L'application ne connaît ni son origine ni ses droits : une boîte de Windows le dit. Il est toujours de classe D (« peut inventer »), avec l'étiquette « Droits incertains », et passe les mêmes contrôles et le même essai.

### 8. Ce qui est au catalogue
| Modèle | Usage | Licence | Classe | Taille |
|---|---|---|---|---:|
| PULSE ×2 et ×4 | agrandir | MIT | D | 1,4 Mo chacun |
| NAFNet-SIDD largeur 32 | retirer le bruit | MIT, avec une partie Apache-2.0 | C | 117 Mo |

PULSE est en classe D, « peut inventer » : son auteur ne décrit pas tout son entraînement, et le [doc 06](../docs/06_MODELES_IA.md) impose D en cas de doute.

Adresses fixées à une révision précise. Tailles et empreintes sont celles que le site annonce, relues le 25-12-2026.

**Écarté pour l'instant : NAFNet-REDS largeur 64** (flou de bougé). Le fichier existe, mais sa conversion en ONNX n'est pas assez décrite par celui qui l'a faite.

## Preuves
`crates/core/tests/models.rs` (T16), avec un serveur sur l'ordinateur lui-même : coupure, reprise, faux contenu, renvois piégés, fichier trop gros, place insuffisante, arrêt pendant la mise en place, retour à la version précédente, imports refusés. Lecture d'un fichier ONNX : `crates/core/src/hub/onnx.rs`, dont 20 000 fichiers abîmés au hasard. Client HTTPS : `crates/platform/src/web.rs`.

## Ce qui n'est pas prouvé
- NAFNet n'a pas été téléchargé : son contenu et sa réussite à l'essai restent à constater. S'il ne convient pas, il sera refusé, pas utilisé. Les deux PULSE, eux, passent toutes les étapes, servis par l'ordinateur lui-même.
- La liaison chiffrée avec le vrai site n'a pas été essayée : les essais automatiques ne vont pas sur Internet.
- L'essai dit qu'un modèle marche, pas qu'il est bon. La qualité se juge sur de vraies photos (doc 15).
- La mémoire demandée n'est pas mesurée ; aucun minimum n'est donc annoncé.
- Le fichier de NAFNet a été converti par un tiers, qui dit n'avoir pas changé les poids. Nous ne l'avons pas comparé à l'original.

## Retour arrière
Sans clé publique, le catalogue est indisponible et l'application n'a plus aucune raison de se connecter. Les modèles installés restent utilisables et se suppriment un par un.
