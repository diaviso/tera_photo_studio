# 12 — Sécurité, confidentialité et menaces

## Données sensibles
Photos, métadonnées GPS, chemins/noms, recettes, clés, profils, journaux de paiement, zones de visage. Minimisation : photos locales ; pas d'empreintes biométriques/identification ; pas de télémétrie par défaut ; consentements spécifiques. Logs pas de photo, clé, path complet privé ni réponse API brute. Diagnostics export opt-in redacted et preview. Données de personnes : les exigences juridiques dépendent du pays, du responsable du traitement et des usages ; faire revue juridique avant diffusion commerciale, notamment droits photographiques, confidentialité et éventuelle législation données. Aucun avis juridique universel. Politique de confidentialité locale lisible, rétention configurable. Effacer cache/masque/diagnostic sans effacer originaux.

## Threat model
| Menace | Mesures | Test |
|---|---|---|
| Image malformée / bomb | magic bytes, limites, decode worker, timeout, patch codecs | fuzz corpus, grosse dimension et TIFF invalide |
| Traversal / zip slip / symlink / junction | canonicalization, handles, reparse check, root grants, validation avant accès, no-follow/handle-safe Windows | chemins UNC/.., junction race, archive dangereux |
| Exécution modèle pickle ou custom op | formats allowlist, trusted packs, pas de chargement pickle non approuvé, custom ops interdites sauf build audité | modèle malveillant refusé |
| Extension/MCP RCE | declarative default, sandbox vérifiée, no shell, allowlist, approval | tenter filesystem et réseau hors périmètre |
| WebView XSS | CSP strict, pas de remote content, sanitizer, UI IPC minimale, aucune injection HTML | payload metadata/path/tool description |
| Vol de clés | DPAPI/Win Credential Manager, refs, UI masked, redaction, no worker env | logs et crash dumps contrôlés |
| SSRF / exfiltration | HTTPS host allowlist par fournisseur, validation redirect, DNS/IP restrictions (local API spécifique), pas d'URL arbitraire, metadata stripping | redirect privé et DNS rebinding simulés |
| Contournement IdentityLock | policy server-side Rust + guard de confiance par rendu, matrice du doc 19, plan hashing | IPC forged, preset override, output tampering, une demande interdite par cellule de la matrice |
| Page web compromise simulant un clic | confirmations sensibles en boîte native affichée par Rust (ADR-04) | appel IPC direct sans confirmation : refus |
| Overwrite source | identité fichier/handle, hash, même volume safe publish, no overwrite original | collision, hardlink/junction, external disk |
| Supply chain | lockfiles, provenance, signatures, SBOM, audit, reproducible builds autant que possible | tamper update, hash mismatch |
| Paiement non consenti | plan scoped consent, cost reservations, no retry ambiguous | double submit, timeout, dépassement budget |
| Perte données | transactions, WAL, backup/restore, staged output | kill app, disque plein |
| Déni service | limites files, CPU/VRAM, taille IPC, cancellation, backpressure | batch 500, images monstrueuses |
| Fuite visage | no opaque input protected, no cloud by default, metadata scrub | intercept payload, thumbnail metadata |
| Attaques locales non privilégiées | staging ACL per-user, no debug port, named handles, dll search path safe | injection DLL/path, autre process utilisateur selon menace |

## Tauri
Capabilities par fenêtre (main, settings, preview), allowlist commandes métier, pas de fs/shell génériques exposés au JS. Exécution sidecar par Rust, exécutable exact catalogue, args fixés ; WebView interdit navigation externe et ouverture URL non autorisée. Liens docs ouvrent browser après validation. CSP restrictive, assets bundlés, aucune script injection, disable devtools production selon environnement. Ne pas exposer dev server en prod. URI preview limitée à artifacts via handles ; MIME correct et contrôle accès. Aucun localhost HTTP public. App standard user, pas d'admin requis.

## Pack et mise à jour
Authenticode si certificat disponible et validation Windows, signature update Tauri distincte, clés signing protégées en CI secrets ; pas de clé privée repo. Signatures catalog manifest, échec => quarantine. HTTPS TLS valide, pas disable verification. Dépendances auditées et versions lock, hashes téléchargements. Revue licence code, poids, assets, fonts et DLL. SBOM SPDX/CycloneDX, NOTICE. Aucun exécutable tiers non vérifié. Mise à jour offline manuelle signé ; pas d'auto install pendant jobs sans choix. Rollback compatible DB via backup avant migration.

## Protection/consentements
L'affichage WebView2 est coupé du réseau : sans cela, il envoie de lui-même à Microsoft un numéro d'installation et la version de Windows, et sa bibliothèque de comptes ouvre une connexion à chaque lancement (constats du 24-12-2026, ADR-14). `scripts/install-test.ps1` vérifie à chaque version qu'aucune connexion n'est ouverte et que cette bibliothèque n'est pas chargée. Mode local-only effectif au niveau broker et pack de confiance ; workers dans un AppContainer sans réseau ([ADR-04](../ADR/ADR-04-permissions.md)), tester réseau ; si le GPU l'empêche, l'afficher clairement ; ne pas prétendre sandbox absolue contre un administrateur local. Consentement plan scoped, expiration et révocation ; aucune URL d'input publique accessible indéfiniment ; si signed upload requis, TTL court et redaction. Demander rétention et suppression API si support ; marquer inconnue si non vérifiée. Toute photo soumise par utilisateur requiert droit d'usage. Sécurité des sauvegardes : ACL, emplacement choisi, avertissement cloud folder, option chiffrement uniquement si implémentée avec gestion clé adéquate.

## Incident
P0 critique: altération source, identité guard bypass, secret exposé, exfiltration, mauvais paiement -> stop release/disable moteur, préserver journaux expurgés, révoquer clé/token, restaurer depuis backup, rapport et correctif. P1: crash répétitif/perte preview -> rollback, workaround connu. Politique de support, version, canal et date documentés. Pas de promesse sécurité absolue. Audit indépendant avant exploitation commerciale.
