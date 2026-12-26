# 11 — Contrats IPC et schémas

## Standards
IPC Tauri typée. Core Rust est seule autorité. Aucun endpoint HTTP local exposé. Enveloppes JSON Schema v2020-12 avec additionalProperties false pour entrées sensibles ; nombres finis/checked, chaînes bornées, IDs UUID (ou catalogue slug), type enum strict, path uniquement via handle accordé. Tous les DTOs partagés générés TS et testés côté Rust. Version `protocolVersion:1`, négociation à handshake, erreur incompatible ; migrations schéma explicites. Taille max messages (p. ex. 1 MiB à qualifier), images par fichiers staging/handles, jamais base64 massive dans IPC. Événements non source de vérité : UI resynchronise via snapshot/révisions. Correlation ID et séquence.

### Où sont les contrats
| Élément | Emplacement |
|---|---|
| Source unique, à modifier | types Rust de [crates/protocol](../crates/protocol/src/lib.rs) |
| Schémas JSON générés | [contracts/schemas](../contracts/schemas/protocol.schema.json) |
| Types TypeScript générés | [contracts/generated/protocol.ts](../contracts/generated/protocol.ts) |
| Exemples valides et refus attendus | [contracts/samples](../contracts/samples/refused.json) |

Le choix est expliqué dans l'[ADR-13](../ADR/ADR-13-contrats.md). `scripts/generate.ps1` refait les fichiers générés ; `scripts/check.ps1` refuse tout écart.

- **Entrée unique** : une donnée externe est lue par `decode`, qui contrôle la taille (1 Mio), le JSON, le schéma, puis les règles qu'un schéma n'exprime pas. Une erreur indique l'endroit et la règle, jamais la valeur reçue.
- **Réponses** : `{protocolVersion, correlationId, ok:true, data}` ou `{protocolVersion, correlationId, ok:false, error}`. L'erreur porte un code fermé, une clé de texte traduit et `retryable`.
- **Commandes définies** : celles des versions 0.1 à 0.4. Les autres reçoivent leur contrat au début de la phase qui les livre ; d'ici là, elles sont refusées. La liste avec les phases est dans [commands.json](../contracts/schemas/commands.json).
- **Mode de protection** : aucune commande de recette, de preset ou de workflow ne le contient. Il est hérité et ne change que par `identity.setMode`. `variant.select` rouvre une variante dans le mode qu'elle avait ; s'il protège moins que celui que l'on quitte, la même boîte native le demande.
- **Rendu** : outre la taille et le format, il porte la qualité (JPEG et WebP seulement), l'espace couleur et le sort des informations de prise de vue. Sans choix, la position GPS est retirée. Le cœur n'écrit le WebP que sans perte : une demande de WebP avec une qualité est refusée.
- **Retouche** : `recipe.validate` rend les réglages ramenés à une borne, avec la valeur demandée et la valeur gardée. `recipe.commit` exige la révision attendue, sinon `errors.changed_meanwhile` ; une recette identique ne crée rien. `recipe.restore` crée une nouvelle révision. Avec `coverage.confirm`, dire qu'une personne peut être présente efface la déclaration ; la réponse compte les retouches ramenées aux bornes.

## Catalogue commandes obligatoires
Toutes vérifient permissions, existence, limites ; pagination `cursor,limit<=200`, ou par rang pour la grille de photos ([ADR-15](../ADR/ADR-15-phototheque-0.2.md)), filtres typed. Écriture prend expected revision/version quand nécessaire.
| Commande | Entrée | Sortie |
|---|---|---|
| system.capabilities | {} | OS, runtimes, hardware, disk, locale |
| system.benchmark | mesurer, ou relire seulement | travail lancé ; mesures faites sur cet ordinateur, puce ou raison d'une absence |
| picker.open | purpose, types, multiple | grants/timebound handles |
| project.create/list/update/archive | fields, cursor, expectedVersion | projet(s) |
| asset.import | handles, projectId, recursive | import job |
| asset.list/select | critères, tri, rang de départ | page de photos ; identifiants seuls |
| asset.legend | id | titre, description, auteurs, droits et mots-clés relus dans le fichier |
| asset.get/describe/reveal | id, ids | détail ; points communs d'une sélection ; ouvre l'Explorateur |
| asset.annotate/tags/collections/projects | ids, changement | reçu annulable |
| asset.remove/restore/purge | ids | reçu ; `purge` est définitif et réservé aux photos retirées |
| asset.relink | dossiers accordés, ids | travail : originaux retrouvés par empreinte |
| asset.analyze | ids, vide pour toutes | travail : netteté, lumière, ressemblance |
| library.overview/undo | projet ; numéro de changement | compteurs, dossiers, albums, étiquettes |
| collection.create/update/remove | nom, critères, expectedVersion | album manuel ou dynamique |
| coverage.get/zones | assetIds ; assetId | états, raisons d'un doute, photo déjà regardée ou non ; carte des zones protégées en 256 niveaux et têtes ajoutées |
| coverage.search | assetIds, vide pour toutes celles qui restent | travail : recherche des personnes |
| coverage.confirm | assetIds, réponse `zones`, `nobody` ou `forget`, têtes ajoutées | états, photos acceptées, photos laissées, retouches ramenées aux bornes ; boîte native si l'application a vu quelqu'un ; en groupe, ces photos-là sont laissées |
| duplicates.list/dismiss | projet, nature, rang ; ids | groupes proposés ; « ce ne sont pas des doublons » |
| cohort.list/split/merge/setReference | projet, scène et version attendue, photos | scènes, leur référence, écart de lumière et de couleur de chaque photo ; reçu annulable |
| recipe.get/validate/commit/history/restore/label | photo, réglages, révision attendue ; pour `history`, toutes les étapes ou seulement les nommées ; pour `label`, une étape et son nom, ou `null` | recette, bornes permises, ce qui a été ramené à une borne, cadre et taille obtenus ; les zones retouchées font partie des réglages |
| variant.list/create/select/rename/remove | photo, variante, nom, révision attendue | variantes de la photo, avec celle qui est ouverte et leur mode ; créer ou ouvrir rend la recette courante et ce qui a été ramené à une borne, `applied` faux si l'utilisateur a refusé ; supprimer rend un reçu annulable, et la variante ouverte ne se supprime pas. 20 par photo au plus |
| recipe.pickWhite | photo, réglages en cours, endroit désigné | température et teinte qui rendent cet endroit gris, ou refus s'il est brûlé, trop sombre ou vide |
| identity.setMode | assetId, mode, expectedRevisionId | recette courante, réglages ramenés aux bornes, `applied` faux si l'utilisateur a refusé ; boîte native si le mode est moins protecteur, étape « variante » en quittant Documentaire |
| preview.request/cancel | photo, révision ou brouillon ou résultat, partie visible, volet ; `mark` : rang d'une zone du brouillon à montrer en couleur vive, là où elle a le droit d'agir | numéro d'aperçu ; avec `proof` (espace ou profil, intention, alerte), la photo passe à l'épreuve |
| compare.resolve | photo, résultats | résultats et passage de la photo cadrée à chacun |
| workflow.list/validate/simulate | graphe ; photos | enchaînements livrés et personnels ; défauts situés par étape ou par lien, ordre ; par photo : état de chaque étape et sa raison, retouche, taille, place et durée. Rien n'est lancé |
| workflow.save/delete/import/export | nom, graphe ; fichiers `.teraflow` ou dossier accordés | version de plus, les anciennes restent ; un fichier importé ne remplace jamais un enchaînement |
| recipe.suggest | photo, réglages en cours | photo mesurée ou non, suggestions : ce qui a été vu, compté ou estimé, réglages proposés |
| recipe.spread | style et dosage, ou photo modèle, étape copiée et parties à reprendre (lumière, couleur, courbes, détails, effets, cadre, zones, réparations) ; photos | reçu annulable, photos changées, ramenées à une borne et pour quels réglages, laissées telles quelles |
| preset.list/save/favorite/delete | style personnel, nom, réglages | liste des styles, livrés et personnels |
| preset.apply | photo, réglages d'avant le style, style, dosage | réglages obtenus et bornes, sans rien enregistrer ; réglages du style sans objet |
| preset.import/export | fichiers ou dossier accordés | styles ajoutés, fichiers refusés et pourquoi ; nom du fichier écrit |
| profile.list/import/remove | fichiers `.cube` accordés | tables de couleurs, écart sur les teintes de peau |
| icc.list/import/remove | fichiers ICC accordés | profils d'écran et d'imprimante ; ajoutés, refusés et pourquoi |
| batch.plan | assets + workflow + policy + profiles ; `enhance` pour ajouter le détail estimé par un modèle : dosage de 0 à 1, processeur seul ou non ; pour un enchaînement, `folderGrantId` : dossier choisi dans la boîte de Windows, sans taille ni `enhance` | immutable plan, estimates ; parmi les avertissements, chaque raison de garder la méthode classique et le nombre de photos |
| batch.start | planId, planHash, consentRefs | batch/job IDs ; `changeId` si un enchaînement a retouché des photos : `library.undo` les remet |
| queue.list/get/pause/resume/cancel/retry/reprioritize | ids, version ; `pause` et `resume` aussi pour un lot entier | state snapshot ; la pause arrive à la fin de l'étape en cours, qui sera refaite |
| batch.report | lot | faites, à vérifier, en échec, temps, pixels, modèle, fichiers ; une ligne par photo |
| batch.saveReport | lot, dossier accordé, CSV ou JSON | nom du fichier ; cellules neutralisées contre les formules de tableur |
| watermark.list/save/import/remove | texte, ou logo accordé ; place, taille, opacité | filigranes gardés ; un filigrane n'est jamais posé sur une personne protégée |
| sheet.start | photos, titre, grille, dossier accordé | travail ; pages A4 à 300 points par pouce |
| guard.get/review | artifactId ; guardId, artifactSha256, accept ou refuse | dernier contrôle : verdict, raisons, écarts mesurés, endroit le plus touché (`at`, en parts de la photo cadrée, jamais repris dans la provenance), `classicOnly` faux si un détail appris a servi, avis donné, et `blockedKey` si le résultat ne peut pas sortir aujourd'hui ; accepter passe par une boîte native |
| export.plan | master artifact IDs, RenditionSpec[] : `dimension` en mode `box` avec `cover` ou `pad` donne un format exact, destinationGrant, modèle de nom : texte et `{stem}`, `{index}`, `{width}`, `{height}` ; à plusieurs fichiers, `{stem}` ou `{index}` est exigé | rendus prévus, chemins, validation, estimation ; `refused` compte ceux qui ne sortiront pas, et ils viennent en tête, avec leur raison |
| provenance.get | artifactId ou exportId, un seul des deux | rapport sans biométrie, avec le modèle appris, sa puce et son dosage, ou la raison de s'en être passé ; pour un fichier exporté, avec son empreinte |
| export.start/cancel/list/reveal | plan ID+hash, collision decision ; exportId | export IDs ; ouvre l'Explorateur |
| model.catalog/installed | — | catalogue signé ou raison de son absence ; modèles installés et place prise |
| model.probe | modèle, version | à lire avant d'installer : taille, site, licences en entier, place, empêchements, `planHash` ; aucun réseau |
| model.install | modèle, version, `planHash` ; confirmation dans une boîte native | tâche, ou refus de l'utilisateur |
| model.import | fichier ONNX accordé ; confirmation dans une boîte native | tâche ; classe D d'office |
| model.pause/resume/cancel | tâche | tâche ; annuler efface ce qui est déjà reçu |
| model.remove/selfTest | modèle, version | modèles restants ; résultat de l'essai |
| provider.list/configure/test/estimate/revoke | interrupteur, budget ou clé ; la clé se donne dans une boîte native ; photo, taille et dosage | état sans secret ; prix lu et daté, coût estimé, réserve, plan |
| provider.submit/tasks/reconcile/log | plan, empreinte et accord ; vérifier ou abandonner un envoi incertain | travail lancé ; envois, dépenses et connexions, sans contenu ni clé |
| consent.create/revoke/list | plan et empreinte ; confirmation dans une boîte native | accord d'un seul envoi : service, modèle, empreintes, coût maximal, échéance |
| cost.list | mois, cursor | estimé, réservé, réel, inconnu |
| extension.list/inspect/install/disable/remove | fichier accordé, puis empreinte de ce qui a été montré | manifeste, contenu, état ; aucun droit |
| mcp.list/register/unregister | nom, adresse https, jeton ou non ; confirmation native | état du serveur, sans jeton |
| mcp.discover/call/cancel | serveur, outil, empreinte de sa description, arguments JSON ; confirmation native | outils tels que reçus ; suggestion de réglages validée, ou refus |
| settings.get/update/reset | sections typées, remplacées en entier | réglages |
| storage.get/move/clear | dossier accordé | place occupée ; images de travail déplacées ou effacées |
| backup.create/list/verify/reveal | dossier accordé, copie | copie du catalogue, contrôle et simulation |
| backup.restore | copie de la liste ou dossier accordé, une seule des deux ; confirmation dans une boîte native | acceptée ou non ; la copie, mise à niveau et contrôlée, prend sa place à l'ouverture suivante |
| diagnostics.export/clear | aucun dossier : texte à relire ; dossier accordé : enregistre ce même texte | texte sans nom, chemin ni clé ; nom du fichier écrit ; journal effacé |
| updater.status/check/install | annonce signée accordée, ou aucune pour l'adresse fixée à la construction ; version, confirmation dans une boîte native | version, prête ou non, en ligne ou non, version trouvée, version précédente gardée ; installateur lancé ou non |

Noms Tauri : une commande s'appelle avec `_` à la place du point (`asset_import`). Tauri refuse le point dans un nom d'événement : tous les événements passent par le canal unique `tp:event` et portent leur nom dans `body.event`.

Events: job.progress, job.state, batch.state, preview.ready/error, model.state, catalog.changed, guard.reviewRequired, export.state, storage.warning, settings.changed. Chaque payload id/status/seq, subscribers scoped, aucun absolute path arbitraire. Debounce UI ; poll snapshot après reconnexion. Pixels d'aperçu : mémoire partagée WebView2, en lecture seule côté page, créée une fois par fenêtre ; l'événement preview.ready ne porte que l'en-tête (generation, dimensions, position dans la mémoire, durée) ([ADR-01](../ADR/ADR-01-stack.md)). Miniatures : lecture locale contrôlée par ID+lease, pas de file:// générique.

## Worker protocol stdio
JSON-RPC 2.0 framed newline UTF-8 ; stdout réservé protocole, stderr logs redacted, max line. Démarrage signée/versionnée par Rust ; env minimal, cwd job staging, handles résolus en chemins de travail autorisés. Rust valide outputs et limite temps/ressources. Messages :
- hello : le cœur envoie protocolVersion et buildHash ; le worker répond avec runtimeId et operations. Puis selfTest.
- run : id de requête, étape (operation et params typés), inputs avec leur empreinte, output relatif, taille attendue, budget, policy. Une sonde (`image.probe`) est une opération.
- opérations : `image.probe`, `image.decode`, `image.thumbnail`, `image.reduce`, `develop.thumbnail`, `classic.resample`, `preview.render`, `image.sample`, `image.profile`, `image.encode`. `image.profile` ouvre un profil ICC dans les deux sens et rend son nom. Celles qui développent une photo reçoivent sa recette et, si elle s'en sert, la table de couleurs en seconde entrée ; pour une épreuve, le profil importé vient en dernier. `image.encode` accepte en seconde entrée la copie de l'original, pour reprendre les informations de prise de vue, et le nombre d'étoiles à écrire avec elles (`stars`, de 0 à 5).
- progress(requestId, phase, done, total) et heartbeat, sans réponse attendue.
- result de type hello, self_test, probe, file ou preview_frame ; core ne fait pas confiance au hash déclaré, recalcule. Après la ligne `preview_frame` viennent exactement `payloadBytes` octets de pixels : seul contenu binaire admis sur stdout, éprouvé en E2.
- cancel(requestId), confirmé par l'erreur `CANCELLED` de la requête visée ; shutdown ; typed error. Aucun outil shell ni accès secret.
Example request:
```json
{"jsonrpc":"2.0","id":"7d2f0a52-3c1e-4b7a-9a61-0f5d2c8e4b10","method":"run","params":{"protocolVersion":1,"jobId":"2b9c6c1e-5f0d-4e0a-8a3b-6d1f7c2e9a44","step":{"operation":"classic.resample","params":{"development":{"adjustments":{"exposure_ev":0.5},"people":null,"shotKelvin":null},"target":{"width":3840,"height":2560},"kernel":"lanczos3_clamped"}},"inputs":[{"path":"inputs/selected.tiles","sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}],"output":"outputs/candidate.tiles","expected":{"width":3840,"height":2560},"budget":{"maxRamBytes":2147483648,"timeoutMs":120000},"policy":{"mode":"STRICT","denyGenerative":true}}}
```
Cet exemple est vérifié par un test. Path traversal rejeté, no symlink/reparse escapes, aucun accès sources. Budget illustratif par job variable, timeout réaliste mesuré. Worker peut seulement lire allocations et écrire outputs. IPC policy attestation et guard final (`export_guard`) dans le cœur Rust, qui ne lit que le format interne à tuiles brutes.

## Erreurs UI
FORMAT_UNSUPPORTED -> info codec ; SOURCE_CHANGED -> relink/reimport ; GPU_OOM -> proposer tuile/runtimes locaux (pas cloud) ; GUARD_REJECTED -> review conservatrice ; CONSENT_REQUIRED -> page accord ; REMOTE_UNKNOWN -> réconciliation ; OUT_OF_SPACE -> espace/gestion cache ; NETWORK -> offline/cache ; LICENSE_BLOCKED -> alternative licite ; CANCELLED -> état non erreur. Toute erreur récupérable conserve paramètres. Les logs détaillés doivent être redactés, message utilisateur concret.
