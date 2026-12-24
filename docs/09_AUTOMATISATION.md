# 09 — Automatisation, workflows et files durables

## Assistant intelligent local
Pas besoin d'un LLM payant pour auto-retouche. Analyser par heuristiques mesurables et pack de modèles approuvé : dimensions, EXIF, clipping, histogramme per channel, balance estimée (pas forcément neutre), bruit estimé, variance Laplacien normalisée à échelle, compression, textures, détection sujet/visages, luminosité locale, cohorte. Les seuils sont calibrés par corpus et versionnés ; métriques avec confidence ou unknown. Règles : bruit élevé -> denoise prudent ; image sous-exposée -> EV limité + contrôler clipping ; flou sévère -> restaurer seulement si autorisé, sinon prévenir ; visage incertain -> classique complet, sans revue (ADR-12) ; ressource mémoire insuffisante -> réduire tuile/fallback local. Aucune auto-suppression, aucun modèle choisi sur une marque d'appareil seule.

Créer un Plan explicable avec liste d'étapes, paramètre, raison, moteur/version, politique, estimation stockage/temps/coût, niveau intervention et warnings. Permettre modifier et sample. Une éventuelle IA conversationnelle (locale ou API explicitement choisie) peut produire **proposition JSON** limitée au DAG, pas exécuter des commandes. Ne jamais envoyer photo ou metadata au LLM sans consentement. Slash commands ouvrent la proposition, pas auto-run. Aucun choix opaque en cas de confiance basse.

## Cohortes / harmonisation
Grouper exact SHA, quasi-doublons pHash avec distances calibrées et user review ; timestamp et appareil/exposition/embedding visuel non biométrique optionnel (éphémère, pas d'identification faciale), histogrammes et scènes. Présenter collections candidates, permettre split/merge manuel. Choisir référence par qualité (pas d'identité ni esthétique de personne), synchroniser WB/tone/HSL modérés, conserver adaptation exposition par image. Afficher écart par image, pas de moyenne arbitraire sur scènes distinctes. Aucune fusion/suppression automatique. Mode événements : sample stratifié par cohorte, faible qualité et présence de personnes.

## Workflow DAG
Port types AssetRef, ImageArtifact, MaskRef, Metrics, ProtectionContext, Recipe, ReviewToken, ApprovedArtifact, ExportReceipt. Nodes : INPUT, PROBE, DECODE, ANALYZE, PROTECT, RAW_DEVELOP, COLOR, CLASSIC_DENOISE, MODEL_ENHANCE, RESAMPLE, MASK_EDIT, REMOVE, RESTORE, COMPOSE, QC, REVIEW, EXPORT; BRANCH déterministe selon metrics ou capability ; SKIP explicite. Workflow JSON schema version 1 ; DAG acyclique, max 100 nodes et param bounds ; un seul input image par instance ; multiples export outputs possibles ; un QC par rendu exporté, exécuté par EXPORT pour chaque taille dérivée du maître approuvé (doc 05) ; pas de cycles ni eval. Validateur topological sort + port type + required inputs + capability availability + identity policy + path resolution + metadata + cost. Pour toute sortie chemin passe QC+policy+required review. Les nœuds non typés ou version inconnue sont rejetés. Une version de graph immuable par lot.

| Nœud | Entrées | Sorties |
|---|---|---|
| INPUT | — | `asset` AssetRef, `mask` MaskRef (dessiné à la main sur cette photo, s'il existe) |
| PROBE | `asset` | `metrics` Metrics |
| DECODE, RAW_DEVELOP | `asset` | `image` ImageArtifact |
| ANALYZE | `image` | `metrics` Metrics |
| PROTECT | `image`, `metrics` | `context` ProtectionContext (couverture, masques, politique signée) |
| COLOR, CLASSIC_DENOISE | `image`, `context` | `image` |
| MASK_EDIT, REMOVE | `image`, `mask`, `context` | `image` |
| RESAMPLE | `image` | `image` |
| MODEL_ENHANCE, RESTORE | `image`, `context` | `image` (candidat) |
| COMPOSE | `reference`, `candidate`, `context` | `image` |
| QC | `image`, `reference`, `context` | `approved` ApprovedArtifact ou `pending` ReviewToken |
| REVIEW | `pending` | `approved` |
| EXPORT | `approved` | `receipt` ExportReceipt |
| BRANCH | `metrics` | `yes`, `no`, `unknown` |

- **Branchement** : `yes`, `no` et `unknown` se relient au port facultatif `when` de COLOR, CLASSIC_DENOISE, MODEL_ENHANCE ou RESTORE. Un nœud non activé rend son image d'entrée inchangée. Une mesure absente active `unknown`.
- **Entrée unique** : une entrée reçoit un seul lien, sauf `approved` d'EXPORT, qui peut venir de QC et de REVIEW : un seul des deux se produit.

Exemple : `/4KUpgrade` avec modèle disponible.

```json
{
  "schemaVersion": 1,
  "workflowId": "upgrade-4k",
  "version": 1,
  "nodes": [
    {"id":"a","type":"INPUT","params":{}},
    {"id":"b","type":"DECODE","params":{}},
    {"id":"c","type":"ANALYZE","params":{}},
    {"id":"d","type":"PROTECT","params":{"policy":"inherit"}},
    {"id":"e","type":"COLOR","params":{"preset":"natural-01"}},
    {"id":"f","type":"RESAMPLE","params":{"dimension":{"mode":"long_edge","pixels":3840},"mode":"fidelity","upscaleOnly":true}},
    {"id":"g","type":"MODEL_ENHANCE","params":{"dimension":{"mode":"long_edge","pixels":3840},"upscaleOnly":true,"detailStrength":"policy_default","ifUnavailable":"skip"}},
    {"id":"h","type":"COMPOSE","params":{}},
    {"id":"i","type":"QC","params":{}},
    {"id":"j","type":"EXPORT","params":{"profile":"web-jpeg"}}
  ],
  "edges": [
    {"from":"a.asset","to":"b.asset"},
    {"from":"b.image","to":"c.image"},
    {"from":"b.image","to":"d.image"},
    {"from":"c.metrics","to":"d.metrics"},
    {"from":"b.image","to":"e.image"},
    {"from":"d.context","to":"e.context"},
    {"from":"e.image","to":"f.image"},
    {"from":"e.image","to":"g.image"},
    {"from":"d.context","to":"g.context"},
    {"from":"f.image","to":"h.reference"},
    {"from":"g.image","to":"h.candidate"},
    {"from":"d.context","to":"h.context"},
    {"from":"h.image","to":"i.image"},
    {"from":"f.image","to":"i.reference"},
    {"from":"d.context","to":"i.context"},
    {"from":"i.approved","to":"j.approved"}
  ]
}
```
Si `MODEL_ENHANCE` est sauté (modèle absent ou couverture non confirmée), COMPOSE renvoie la référence : le résultat est l'agrandissement classique. Les noms de ports ci-dessus sont normatifs ; un test compare ce tableau et cet exemple aux contrats. Un node COMPOSE ne peut inventer une reference : celle de COMPOSE et de QC doit descendre uniquement de traitements classiques, sinon le graphe est refusé ; utilisation du contexte signé de policy. Conditions limitées comparaisons métriques (op enum, valeur typée, unknown branch) ; aucune expansion de code, pas d'exécution système ni chemin arbitraire.

## Scheduler persistant
Job : QUEUED -> PLANNING -> RUNNING -> QC -> NEEDS_REVIEW ou READY_EXPORT -> EXPORTING -> COMPLETED. Annexes : PAUSE_REQUESTED -> PAUSED -> QUEUED ; CANCEL_REQUESTED -> CANCELLED ; RETRY_WAIT -> QUEUED ; NEEDS_RECONCILIATION ; FAILED ; BLOCKED. Transitions uniquement core, compare-and-swap dans DB. Lease worker avec heartbeat timeout ; crash -> reconcile step (artifact hash, remoteId, journal). Export idem key stable, network submit idem si provider supporte, sinon manual reconcile. Annuler local : flag et check entre tuiles/nœuds, arrêter process isolé si timeout, nettoyer .partial ; cloud cancellation best-effort, pas de promesse remboursement. Pause au safe point, preserve intermediate ; cancel garde sources et audit minimal. Retry erreurs transitoires borné (max 3 automatique, exponential jitter) ; erreur licence/permission/policy/input permanente non retry. Jobs success partiels restent exportables selon guard.

Concurrence : 1 GPU inference par GPU par défaut, CPU threads bornés, I/O séparée, cloud max 1–2 par provider/quotas ; file priorisée interactive preview avant lot sans starvation. Reserve RAM/VRAM/disque avant dispatch, adaptive tiles, backpressure, cache quota. ETA mesurée des jobs comparables, confidence, indeterminate sinon. Progress par phases/tuiles réellement finies, agrégation pondérée avec incertitude. Budget et consentement par plan. Job attempt journaling avec idempotence. Dossier staging par job, outputs atomiques. Vérifier empreinte avant chaque relance.

## Lot complet
Photo selection → états de couverture et confirmation groupée facultative ([ADR-12](../ADR/ADR-12-couverture.md)) → plan simulation → sample → confirmation → reservation → run → review queue → export → résumé. Statistiques : réussites/échecs/annulations/revues, temps, nombre pixels, modèles réels, coûts connus/inconnus, sources inchangées vérifiées. Export CSV/JSON rapport optionnel sécurisé contre formule Excel (cellules externes neutralisées), sans photos ni secrets. Reprendre sur crash et changement chemin via guidage. Tests 100/500, pause, kill, erreur par fichier, 429, no space, photo supprimée, duplicate destination.
