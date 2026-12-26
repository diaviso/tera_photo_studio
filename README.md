# TeraPhoto Studio — dossier de développement intégral
**Spécification normative · Windows desktop · 24 décembre 2026 · v1.1 documentaire** ([changements](CHANGELOG.md))

Vous n'êtes pas développeur ? Commencez par le [guide du titulaire](GUIDE_TITULAIRE.md).

> Améliorer la photographie, jamais réinventer la personne.

Ce dossier est destiné à être placé à la racine du futur dépôt. Il contient les instructions de construction du logiciel et le code déjà livré : la version 0.9 importe, range, retouche, répare, protège les personnes, agrandit avec ou sans IA locale, propose des réglages, enchaîne les étapes, traite des lots de 500 photos et exporte, photos RAW comprises ; un service externe reste facultatif et fermé d'office ([registre](IMPLEMENTATION_STATUS.md), [limites](KNOWN_LIMITATIONS.md)). Toutes les fonctions du périmètre ci-dessous appartiennent à la livraison 1.0 : les phases donnent des versions internes installables (0.1 à 0.9), pas des versions amputées. Les fonctions tierces nécessitant autorisation, matériel ou abonnement sont conditionnées explicitement ; aucun bouton factice n'est admissible.

## Démarrage de l'IA codeuse
1. Copier ce dossier (y compris `AGENTS.md`) à la racine du projet.
2. Lire AGENTS, les [ADR](ADR/README.md), puis **tous** les documents, dans l'ordre. Ne pas modifier un projet existant avant inventaire.
3. Tenir à jour [IMPLEMENTATION_STATUS.md](IMPLEMENTATION_STATUS.md), les ADR et le [CHANGELOG](CHANGELOG.md).
4. Exécuter P0 du plan. Valider réellement la chaîne Windows et les licences avant de promettre les capacités.
5. Implémenter chaque tranche complète de bout en bout avec les tests associés. Ne jamais appeler « terminé » une fonction simulée.
6. Exécuter les gates de sortie sur Windows réel et recueillir les preuves. Une IA ne doit pas inventer de benchmark ou résultat de test.

## Commandes du dépôt
| Commande | Effet |
|---|---|
| `pwsh -NoProfile -File scripts/setup.ps1` | vérifie les outils ; ajouter `-Installer` pour préparer le poste |
| `pwsh -NoProfile -File scripts/check.ps1` | contrôle tout ; `-Rapide` ou `-EnLigne` au besoin |
| `pwsh -NoProfile -File scripts/generate.ps1` | refait les schémas et les types |
| `pwsh -NoProfile -File scripts/libraw.ps1` | construit à part le lecteur de photos RAW ; télécharge ses sources la première fois |
| `pwsh -NoProfile -File scripts/build.ps1` | construit l'installateur dans `.local/livrables`, et le lecteur RAW s'il manque |
| `pwsh -NoProfile -File scripts/install-test.ps1` | essaie l'installateur sur ce compte Windows |

Les contrats sont dans `crates/protocol` et `contracts/`, les images de test dans [fixtures](fixtures/README.md).

## Index de référence
| Document | Autorité |
|---|---|
| [AGENTS](AGENTS.md) | Instructions impératives pour le codeur |
| [00_PRD](docs/00_PRD.md) | Vision, périmètre, exigences et critères fonctionnels |
| [01_ARCHITECTURE](docs/01_ARCHITECTURE.md) | Stack, structure, frontières et décisions |
| [02_DESIGN_SYSTEM](docs/02_DESIGN_SYSTEM.md) | Direction artistique, composants, responsive, motion |
| [03_ECRANS_ET_UX](docs/03_ECRANS_ET_UX.md) | Écrans complets et parcours utilisateurs |
| [04_PIPELINE_IMAGE](docs/04_PIPELINE_IMAGE.md) | Traitements, formats, couleurs et qualité |
| [05_IDENTITYLOCK](docs/05_IDENTITYLOCK.md) | Garantie comportementale, masques, contrôles et tests |
| [06_MODELES_IA](docs/06_MODELES_IA.md) | Moteurs locaux, installation, compatibilité, licences |
| [07_API_CLOUD_ET_MCP](docs/07_API_CLOUD_ET_MCP.md) | Connecteurs, extensions, coûts, permissions |
| [08_PHOTOTHEQUE_ET_DONNEES](docs/08_PHOTOTHEQUE_ET_DONNEES.md) | Bibliothèque, SQLite, migrations et reprise |
| [09_AUTOMATISATION](docs/09_AUTOMATISATION.md) | DAG, lots, intelligence, files de travail |
| [10_PRESETS_ET_COLORIMETRIE](docs/10_PRESETS_ET_COLORIMETRIE.md) | Profils, recettes, étalonnage, import/export |
| [11_CONTRATS_TECHNIQUES](docs/11_CONTRATS_TECHNIQUES.md) | API IPC, protocoles, DTO, erreurs |
| [12_SECURITE_CONFIDENTIALITE](docs/12_SECURITE_CONFIDENTIALITE.md) | Menaces, protections, secrets et consentement |
| [13_PERFORMANCE_ET_MATERIEL](docs/13_PERFORMANCE_ET_MATERIEL.md) | Budgets mémoire, GPU, tuilage, benchmarks |
| [14_TESTS_ET_QUALITE](docs/14_TESTS_ET_QUALITE.md) | Matrice, fixtures, assertions et critères |
| [15_BUILD_WINDOWS_ET_DISTRIBUTION](docs/15_BUILD_WINDOWS_ET_DISTRIBUTION.md) | Installation, CI/CD, mises à jour, diagnostics |
| [16_PLAN_IMPLEMENTATION](docs/16_PLAN_IMPLEMENTATION.md) | Ordre précis et gates |
| [17_RECETTE_LIVRAISON](docs/17_RECETTE_LIVRAISON.md) | Parcours de réception et définition de fini |
| [18_SOURCES_LICENCES_ET_DECISIONS](docs/18_SOURCES_LICENCES_ET_DECISIONS.md) | Sources vérifiées et registre de vérification |
| [19_MATRICE_OPERATIONS](docs/19_MATRICE_OPERATIONS.md) | Ce qui est permis, par opération, mode et zone |
| [ADR](ADR/README.md) | Décisions d'architecture et leur raison |

**Priorité en cas de conflit :** sécurité, original et IdentityLock > contrats et données > fonctionnalité > design > optimisation. À priorité égale, une ADR plus récente l'emporte, puis le doc 19 pour les permissions. Ne jamais masquer une limitation réelle. Les noms commerciaux cités dans les sources sont des comparaisons techniques, non des affiliations.
