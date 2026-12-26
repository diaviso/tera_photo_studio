# 15 — Build, installation Windows et maintenance

## P0 outillage développeur
Windows 11 x64, VS Code, Git, MSVC C++ Build Tools et Windows SDK, Rust stable MSVC target, Node LTS/pnpm, PowerShell 7, WebView2 ; CPython pour les outils de développement seulement. Installer uniquement sources officielles, versions pin validées. Enregistrer toolchain.lock.md versions et commandes. Workers Rust compilés avec l'application ; environnement Python de `tools/python` isolé et verrouillé, jamais livré.

### Machine de référence (relevé du 24-12-2026)
| Élément | Constat | Action |
|---|---|---|
| Système | Windows 11 Pro N 26H2, session sans élévation, chemins longs activés | convient ; Media Feature Pack présent |
| Processeur, mémoire | Core Ultra 9 275HX, 24 cœurs, 32 Go | convient |
| GPU | NVIDIA RTX 5060 Laptop 8 Go et Intel intégré | permet de tester deux des trois marques |
| Outils | Git, Node 24, pnpm 10, Rust 1.100, Visual Studio Build Tools 2022, SDK 26100, WebView2, Python 3.12 | versions à verrouiller |
| Ajoutés en P0 | PowerShell 7.7.1, dépôt Git local, pilote Edge 159.0.4402.78 | versions dans [toolchain.lock.md](../toolchain.lock.md) |
| Absents | machine virtuelle de test, machine AMD, PC modeste (8 Go) | toujours absents au 25-12-2026 : l'essai sans Internet reste bloqué ; le reste avant P9 |

Workflow dev cible à implémenter :
~~~powershell
pwsh -NoProfile -File scripts/setup.ps1
pnpm install --frozen-lockfile
cargo test --locked --workspace
pnpm --dir apps/desktop run typecheck
pnpm --dir apps/desktop run test
pwsh -NoProfile -File scripts/check.ps1
pwsh -NoProfile -File scripts/build.ps1
pwsh -NoProfile -File scripts/install-test.ps1
~~~
Scripts Set-StrictMode, ErrorActionPreference Stop, chemins validés, exit codes, logs, pas réseau implicite.
- setup.ps1 (**livré**) : inventaire des versions verrouillées ; -Installer prépare Python, pnpm, cargo-deny et le contrôle avant enregistrement ; pas de bypass executionpolicy.
- generate.ps1 (**livré**) : schémas, types TypeScript, et images de test avec -Images.
- libraw.ps1 (**livré en 0.3**) : lecteur RAW à part, `tp-raw.dll`, à partir des sources officielles de LibRaw, libjpeg-turbo et zlib, aux versions fixées et contrôlées. Il les télécharge si elles manquent ; build.ps1 le lance si la DLL n'est pas là.
- heic.ps1 (**livré en 0.9.1**) : lecteur des photos HEIC à part, `tp-heic.dll`, à partir des sources officielles de libde265, à une version vérifiée. Sans elle, l'application refuse les HEIC et le dit.
- build.ps1 (**livré**) : interface, moteur photo et lecteur RAW avec leur empreinte, licences jointes, moteur d'analyse et modèles, application et installateur. En 0.9, il écrit aussi la liste des composants (`…-composants.cdx.json`, format CycloneDX 1.6) et le manifeste (`…-manifeste.json` : version, commit, empreintes, présence d'une signature).
- install-test.ps1 (**livré**) : installe, ouvre, relève les connexions réseau, réinstalle, désinstalle et vérifie que le catalogue reste. `-Effacement` essaie aussi la suppression des données : les vraies sont mises de côté, puis remises.
- check.ps1 (**livré**) : documents, images de test, secrets et données personnelles, format, analyse, tests, contrats, licences ; code de sortie 1 si un seul contrôle échoue. -Rapide avant chaque enregistrement Git ; -EnLigne ajoute les alertes de sécurité publiées. Provider réel opt-in.
- Pas de script d'emballage à part : build.ps1 fait tout. La signature de l'installateur s'y ajoutera avec le certificat ([ADR-08](../ADR/ADR-08-distribution.md)).
- Les mesures de vitesse sont dans l'application (écran de mesure) et dans les essais en fenêtre : pas de script à part.

## CI
**État au 24-12-2026 :** le contrôle est local, automatique avant chaque enregistrement Git. L'exécution sur un serveur demande un hébergement du code et un compte : décision du titulaire, rien n'est créé d'avance. Ce qui suit décrit la cible.

PR Windows x64 Rust/TS et outils Python format/lint/test/contract/fixtures, Linux fast checks seulement. Frozen lockfiles, cache par lock hash. Main : CPU worker integration, installer, scan/SBOM/licence inventory, golden tests. Candidate : signature via coffre, VM propre user standard, update prior version, uninstall, WebView2 offline, E2E UI et GPU qualifié (self-hosted sécurisé, aucun secret sur fork). Release : SemVer, notes, SHA256, manifest signature, support matrix, limitations. Versionner preuves. Aucune donnée privée dans releases.

## Distribution
EXE NSIS per-user principal ou MSI si besoin et validé ; portable uniquement après tests. Installer autonome core classique et CPU, WebView2 bootstrap ou offline runtime légalement redistribuable selon choix documenté. L'utilisateur n'installe pas Node/Python et ne lance pas PowerShell. GPU/model packs séparés. Pas de désactivation antivirus/SmartScreen ; non signé = dev explicitement non signé, pas de bypass recommandé. Authenticode si certificat et vérification, signature updater Tauri distincte. Certificat et frais éventuels choix titulaire, aucun achat automatique. Choix de signature et d'hébergement : [ADR-08](../ADR/ADR-08-distribution.md). Une version interne non signée est produite à chaque phase.

## Release manifest et update
version, appTarget, buildCommit, toolchain, protocol, dbSchema, runtime requirements, assets SHA256, signature, SBOM, NOTICE, known limitations, release notes. Comparer version/signature avant MAJ, staging, backup catalogue, pas update pendant jobs sans accord, migration copie + integrity_check. Crash start/migration => fallback ancienne version/backup, pas downgrade DB incompatible. Pas de MAJ forcée si réseau opt-out ; check manuel et offline bundle signé. Canal stable par défaut.

### Publier une mise à jour (0.9)
Décisions : [ADR-22](../ADR/ADR-22-version-candidate-0.9.md). La clé est créée une fois, par le titulaire, hors du projet.
~~~powershell
cargo run --release --locked -p tp-core --example mise_a_jour -- cle <dossier hors du projet>
$env:TP_UPDATE_KEY = Get-Content <dossier>\mise-a-jour.pub
pwsh -NoProfile -File scripts/build.ps1
cargo run --release --locked -p tp-core --example mise_a_jour -- signer <dossier> <installateur.exe> <annonce.json>
cargo run --release --locked -p tp-core --example mise_a_jour -- verifier <dossier>\mise-a-jour.pub <annonce.teramaj>
~~~
`TP_UPDATE_URL`, facultative, est l'adresse https de l'annonce ; l'installateur est à côté, sous le nom que l'annonce signe. Aucune n'est fixée aujourd'hui. `annonce.json` donne `sequence` (un de plus à chaque annonce), `version`, `dbSchema`, `publishedAt` et `notes` en français et en anglais. Une version construite sans la clé n'accepte aucune mise à jour : la suivante s'installe alors à la main.

## Désinstallation/support
Programme et packs selon choix, conserve catalogue/projets et sources par défaut, jamais effacer originaux/exports. Purge scope app explicite. Diagnostics : version/runtime/driver, erreurs expurgées, self-test/espace ; jamais fichiers clients. Help local FR/EN : démarrage, mode identité, RAW, packs, cloud, récupération lot, backup, raccourcis, problèmes GPU/codecs. Safe mode sans extensions, cache reset non destructif, restore catalogue backup.
