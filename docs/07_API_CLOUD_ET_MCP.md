# 07 — Cloud, API, extensions et MCP

## Principe
Local-first, BYOK (clé de l'utilisateur), aucun abonnement requis pour noyau offline. « Gratuit » dépend des conditions et quotas en vigueur ; ne jamais garantir quota permanent. Aucun fournisseur cloud requis pour installer ou ouvrir le logiciel. Les modèles distants ne sont jamais supposés compatibles Strict : mêmes policy gates et séparation de zone, sinon interdit sur personnes protégées. Ordre d'intégration et règles de coût : [ADR-09](../ADR/ADR-09-cloud.md).

## Connecteurs cibles
| Fournisseur | Capacités à vérifier par endpoint/version | Mode |
|---|---|---|
| Adobe Firefly Services | upscale async, opérations image selon compte, limites de sortie (guide observé max 6K pour upscale) | consentement + droits API ; ne pas afficher 8K natif |
| Replicate | catalogue modèles et jobs prediction, prix par modèle/run | pin modèle/version, estimation et poll |
| fal.ai | endpoints de modèles compatibles, queue/status/cancel selon endpoint | pin endpoint version, limites et coût |
| Stability AI | endpoints upscale/édition réellement disponibles | modèle/version, limites, retours API |
| Connecteur HTTP personnalisé | uniquement schéma contrôlé, méthodes/host allowlist, input/output image | pas d'exécution arbitraire ; admin local + consentement |
| Services locaux | pack offline ou API locale approuvée (si supportée) | ne pas considérer localhost intrinsèquement sûr |

Pour chaque connecteur implémenter et tester au moins l'opération image documentée réellement autorisée par compte ; si l'accès/clé est absent, test contractuel et état non configuré, pas de faux « réussi ». Suivre docs officielles doc 18, stocker mapping endpoint/version, limite taille/image, facturation, rétention, timeouts. Les URLs et payloads de production viennent des docs et d'un test réel ; ne pas extrapoler. Les intégrations sont BYOK et aucune API tierce n'est obligatoirement achetée par le titulaire. Traiter les clés comme secrets.

## Interface adaptateur
probe() -> status/auth/capabilities ; estimate(request) -> currency, min/max si vérifiable, source+date, uncertainty (unknown interdit budget auto) ; submit(request, idemKey) -> remoteId et status ; poll(remoteId) ; cancel(remoteId) best effort ; fetchOutput(remoteId) avec taille/URL/magic vérifiés ; reconcile pour crash ; deleteRemote si proposé avec résultat réel. Erreurs provider normalisées. Les codes 401/403 demandent reconfig ; 429 retry-after borné ; 5xx backoff + jitter ; 4xx non retry ; timeout submit ambigu -> NEEDS_RECONCILIATION, aucun nouvel achat automatique. Tester clé explicite, sans image ; si provider nécessite coût, demander accord.

## Consentements et budget
- écran montre fournisseur, opération, fichiers/quantité et zones effectivement transmises, résolution, metadata supprimées, rétention connue/inconnue, estimation, devise et risque.
- Consentement attaché à planHash, provider ID, modèle/version, artefact hash ou liste hashée, coûts maximum autorisés, expiry, purpose ; révocable avant envoi.
- Estimation FCFA optionnelle uniquement si taux daté/fourni, jamais conversion fictive ; prix origine affiché. Aucun seuil cloud auto sans estimation fiable. Plafond mensuel/projet et réservation transactionnelle coût max. Si inconnue, autorisation manuelle spécifique sans promesse et aucun lot automatique. Si nouveau prix > plafond, pause et validation.
- Ledger : estimate, reserved, actual (si provider), unknown distinct ; ne pas facturer automatiquement l'utilisateur, BYOK peut facturer même après cancel. Reconciliation asynchrone, afficher incertitude.
- Offline : aucun upload ; ne pas basculer cloud en cas de GPU OOM. Retrait de clé supprime secret, désactive futures requêtes, ne garantit pas effacement distant. Source photo jamais envoyée par défaut, seulement artefact nettoyé/autorisé. Cache remote interdit sans besoin/consentement.

## Extension SDK
Par défaut **plugins déclaratifs** : manifest, recettes DAG, LUT, connecteurs HTTP schématisés, modèles ONNX catalogués. Pas d'exécution JS/Python arbitraire dans WebView. Schema ExtensionManifest : id, version, apiVersion, publisher, artifacts hash/signature, capabilities (read_recipe, propose_recipe, run_safe_operator, selected_asset_read, network_host), permissions, UI slots limités et sous contrôle host, licences, minAppVersion. Packages .teraplug ZIP whitelist, taille max, validation et staging. Installer/update/uninstall ; disable immédiat, migration compat, rollback. UI extensions en page dédiée, historique d'exécutions, invalidation des consentements en cas de nouvelle version. Code exécutable seulement si pack approuvé avec isolation démontrée ; sinon blocage. Les fichiers importés ne peuvent accorder permissions.

## MCP
Le produit est **client/hôte** MCP, pas dépendant d'un LLM. Version épinglée : **2026-07-28**. Les révisions 2025-11-25 et antérieures reposent sur une négociation initiale différente : les accepter seulement par le mode de compatibilité décrit dans la spécification, et avec tests. Supporter transport Streamable HTTP avec auth spécifiée par serveur et stdio uniquement pour serveurs locaux approuvés isolés. Pas de shell générique. Registre de serveurs : serverId, transport, URI/exécutable exact autorisé, version, trust status, permissions, domaines, auth secret ref. Découverte des tools et resources, validation schema, descriptions non fiables (prompt injection), afficher arguments exacts et action à approuver. Les prompts/resources du serveur n'ont pas autorité sur politique, chemins, consentements. Par défaut aucune exposition d'image/clé. Tool call nécessite autorisation granulaire, timeout, limites réponse, nonce, audit. Pas de partage inter-serveurs sans accord. Proposer nœud workflow MCP « suggestion de recette » : retour JSON validé, jamais exécution directe ; cloud/MCP ne choisit pas mode identité. Si ajout serveur local exige npx/uvx/install script à la volée, refuser et proposer installation admin vérifiée hors app. Tester capacités de sandbox effectives ou refuser local non fiable.
