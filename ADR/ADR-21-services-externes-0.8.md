# ADR-21 — Version 0.8 : services externes, extensions, serveurs d'outils
**Statut :** DÉCIDÉE · 25-12-2026 · jamais essayée avec une vraie clé ; choix du service à approuver par le titulaire

## Contexte
L'[ADR-09](ADR-09-cloud.md) permet d'agrandir une photo chez un service payant, si le titulaire le souhaite. L'application reste complète sans cela. Cette version ajoute un premier service, les extensions sans programme et les serveurs d'outils MCP.

## Décisions

### 1. « Local uniquement » est actif au départ, et c'est le cœur qui le tient
Tant que l'interrupteur est actif, toute connexion à un service ou à un serveur d'outils est refusée avant de partir, quel que soit l'écran qui la demande. L'ouvrir demande un accord dans une boîte de Windows ; le refermer, jamais. Refermer coupe aussi les envois en attente.

Exception, à approuver : télécharger un modèle d'IA ([ADR-18](ADR-18-modeles-0.5.md)) garde son propre accord et ne dépend pas de cet interrupteur. Rien de la photo n'y part.

### 2. La clé est gardée par Windows et ne passe pas par la page
Une boîte de Windows la demande ; le Gestionnaire d'identification la garde, chiffrée pour ce compte. La base, les journaux, les réponses et les messages n'en contiennent aucune trace : ils savent seulement qu'une clé existe. Elle ne part que vers les sites du service, écrits dans l'application.

### 3. Premier service : fal.ai, modèle SeedVR2 « upscale/image »
Raisons, d'après la documentation lue le 25-12-2026 :
- une file d'attente avec un numéro par envoi, donc une reprise possible après une coupure ;
- le prix se lit par programme, avant l'envoi ;
- la liste des envois récents se lit aussi, ce qui permet de retrouver un envoi incertain ;
- les poids de [SeedVR2](https://huggingface.co/ByteDance-Seed/SeedVR2-3B) sont publiés sous licence Apache-2.0.

Sources : [envoi](https://fal.ai/docs/api-reference/inference-api/queue/submit.md), [suivi](https://fal.ai/docs/api-reference/inference-api/queue/status.md), [résultat](https://fal.ai/docs/api-reference/inference-api/queue/result.md), [annulation](https://fal.ai/docs/api-reference/inference-api/queue/cancel.md), [prix](https://fal.ai/docs/platform-apis/v1/models/pricing.md), [envois récents](https://fal.ai/docs/platform-apis/v1/models/requests/by-endpoint.md), [montants facturés](https://fal.ai/docs/platform-apis/v1/models/billing-events.md), [modèle](https://fal.ai/models/fal-ai/seedvr/upscale/image/api). [Replicate](https://replicate.com/docs/reference/http) a été comparé : sa référence ne montre aucun moyen de lire un prix par programme.

Aucun prix n'est écrit dans l'application : il est lu chez le service et daté. Le service est affiché « non qualifié » jusqu'au premier résultat accepté sur cet ordinateur.

### 4. Un accord vaut pour un envoi, un seul
Il est lié au plan, au service, au modèle, à l'empreinte de la photo, à la retouche, au coût maximal, et vaut quinze minutes. Une boîte de Windows le demande, avec ce qui part et ce que cela peut coûter. Il se retire tant qu'il n'a pas servi. Les photos s'envoient une par une : il n'y a pas d'envoi par lot.

### 5. Le budget se réserve avant l'envoi
Le budget du mois est nul au départ. Avant chaque envoi, l'application réserve le double de l'estimation, au moins un centime ; si le coût est inconnu, elle réserve tout ce qui reste. L'accord, la photo, la protection et le budget sont revérifiés dans la même opération que la réserve. Un montant n'est dit « réel » que si le service l'a donné, ce qui demande une clé ayant le droit de lire la facturation. Sinon il reste « estimé » ou « incertain ».

Ce budget est une barrière de l'application, pas du service : il faut aussi fixer une limite chez lui.

### 6. Un envoi incertain n'est jamais répété
Le service n'offre pas de moyen d'empêcher un doublon. Si la réponse à l'envoi se perd, l'envoi est marqué « incertain ». L'utilisateur peut le chercher chez le service : l'application ne reprend un envoi que s'il est le seul possible. Il peut aussi cesser de chercher ; la somme reste alors comptée au plus haut.

### 7. Aucune personne ne sort de l'ordinateur
Est refusée toute photo où quelqu'un est, ou pourrait être, et tout le mode Documentaire. Le [doc 05](../docs/05_IDENTITYLOCK.md) permettrait d'envoyer des morceaux hors des zones protégées ; refuser est plus simple et plus sûr.

Part seulement une image PNG refaite à partir de la retouche : ni date, ni lieu, ni nom. Le fichier est relu avant l'envoi pour le prouver. Le résultat est décodé dans le moteur isolé, puis suit la même composition et la même garde que l'IA locale. Un échec n'est jamais remplacé en silence par un autre calcul, et un échec local ne propose jamais d'envoyer.

### 8. Une extension est une liste, pas un programme
Un fichier `.teraplug` est un ZIP qui contient un manifeste, des styles, des enchaînements et des tables de couleurs. Tout fichier non annoncé, trop gros, à l'empreinte fausse ou au chemin sortant fait refuser l'ensemble. Le format n'a pas de champ pour demander un droit. L'auteur et la licence affichés sont ceux qu'écrit le fichier, et l'écran le dit. Le ZIP est lu par notre code avec `miniz_oxide` (MIT, Zlib ou Apache-2.0), déjà présent dans l'application par d'autres bibliothèques.

### 9. MCP : version 2026-07-28, par HTTPS seulement
Sources : [spécification](https://modelcontextprotocol.io/specification/2026-07-28), [transport](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http.md), [outils](https://modelcontextprotocol.io/specification/2026-07-28/server/tools.md), [autorisation](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization.md).

- Un serveur à lancer sur l'ordinateur (`stdio`) est refusé : ce serait un programme inconnu avec les droits de l'utilisateur.
- Les descriptions d'un serveur sont montrées comme venant de lui. Si l'une change, l'outil doit être relu avant de servir.
- Chaque appel montre ses arguments exacts dans une boîte de Windows. Aucune photo n'est envoyée.
- Seule une suggestion de réglages conforme au schéma est gardée. Elle est copiée si l'utilisateur le demande ; il la colle lui-même, et la protection s'applique.
- Seul un jeton fixe est accepté. La connexion par compte (OAuth) n'est pas écrite.

### 10. La vitesse affichée est mesurée ici
La mesure développe et agrandit une image inventée, avec les moteurs qui servent aux photos. Ce qui ne peut pas être mesuré est dit, avec la raison.

## Limites
- Rien n'a servi avec une vraie clé : seul un faux serveur local a été écrit pour les essais.
- 24 mégapixels et dix fois au plus par résultat ; image envoyée de 40 Mo au plus.
- Les fichiers reçus restent dans le dossier de données jusqu'à la suppression de la photo, et ne sont pas comptés dans l'écran « Stockage ».
- Un style qui a besoin d'une table de couleurs n'est pas encore permis dans une extension.

## Retour arrière
Retirer le service de la liste du cœur : l'interrupteur, les accords et les dépenses passées restent lisibles. Les tables de `schema_8.sql` peuvent rester vides sans effet.
