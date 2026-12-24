# AGENTS.md — protocole impératif de développement TeraPhoto Studio

## Mission
Livrer une application Windows autonome, moderne, professionnelle, utilisable hors connexion pour les moteurs locaux disponibles, avec traitement individuel et massif, reconstruction optionnelle, retouche non destructive, colorimétrie, préservation des personnes et intégrations modulaires. Interface française par défaut, traduction anglaise complète. Prioriser une interface originale, jamais une copie d'un outil propriétaire.

## Règles non négociables
- Lire `README.md`, `ADR/*.md` et tous les fichiers `docs/*.md` avant le premier code. Le dossier `archives/` contient l'ancienne version : ne pas s'y référer. Si contradiction, appliquer l'ordre de priorité du README et écrire une ADR.
- Ne pas réécrire l'architecture au gré des prompts ; expliquer toute déviation, son coût, les tests, et faire approuver les choix irréversibles.
- Pas de maquettes vides, données fictives dans la production, liens morts, boutons sans action, fonctions TODO exposées, faux traitements, faux pourcentages, faux téléchargements, fausse intégration API, fausse promesse de qualité.
- Aucun secret, photo réelle ou empreinte faciale dans Git, logs, crash reports ou télémétrie. Les tests utilisent des fixtures synthétiques ou licenciées.
- Les originaux sont immuables. Aucune écriture aux sources ni mutation implicite d'EXIF. Toute suppression physique est explicite et séparée (par défaut, retrait du catalogue seulement).
- IdentityLock Strict actif pour chaque nouvelle image et chaque lot. Aucun plugin, modèle, preset, workflow, prompt, import ou appel API ne peut contourner sa politique. Le backend décide. Voir doc 05.
- Interdire le chargement de poids arbitraires exécutables : pas de pickle non approuvé, de scripts distants, de pip/runtime install non contrôlé. Modèles/release épinglés et vérifiés. Respecter licences du code ET des poids.
- Ne pas envoyer d'image à un tiers à l'insu de l'utilisateur. Ne jamais activer le cloud automatiquement après une panne locale. Consentement spécifique et estimation des coûts.
- Ne pas dépendre d'un abonnement obligatoire ou d'un backend permanent pour les fonctions locales. Pas de collecte biométrique, d'identification par base de personnes ni de reconnaissance nominative.
- Ne jamais prétendre « vrai 8K », « détails vrais récupérés » ou « visage identique garanti » si la donnée n'existe pas. Distinguer dimensions, restauration et reconstruction.
- Aucune URL de téléchargement inventée. Documentation officielle et licences à vérifier avant intégration. Ne choisir aucune dépendance en se basant uniquement sur la popularité ou un numéro de version présumé.
- UX responsive aux fenêtres desktop, clavier, écran 125–200 % DPI, contrastes, réduction des animations. Pas de popup pour naviguer ; boîtes natives réservées aux choix de fichiers, confirmations risquées et authentifications.
- Rust autoritaire pour DB, orchestration, sécurité, fichiers, réseau et export final ; UI sans accès direct global au système, worker sans droit d'écraser les sources. Les résultats candidats restent non validés jusqu'au contrôle backend.

## Relation avec le titulaire
- Le titulaire n'est pas spécialiste : l'ingénieur décide des choix techniques, les consigne en ADR et les explique en français simple.
- Lui demander son accord avant toute dépense, création de compte, publication, démarche juridique, suppression de ses données, changement de la promesse IdentityLock ou retrait d'une fonction.
- À chaque phase : une version à essayer et un compte rendu court. Dire franchement ce qui ne marche pas.

## Exécution méthodique
1. Inventaire (repo, dépendances, tests, OS, GPU, drivers, budget, licences).
2. Créer un registre par ID : état NOT_STARTED / IN_PROGRESS / PARTIAL / VERIFIED / BLOCKED ; fichier produit, test, preuve. Aucun statut VERIFIED sur une simple compilation.
3. Commencer une tranche, livrer UI + logique + persistance + erreurs + accessibilité + tests. Tout travail peut être commité dans une branche dédiée.
4. Faire les checks statiques, tests unitaires, intégration, contrats ; sur Windows compiler, installer, lancer le binaire, tester en compte non admin.
5. Documenter la commande réellement exécutée, résultat, captures anonymisées et limites.
6. Ne pas confondre tests Linux et validation Windows ; marquer BLOCKED sans machine adaptée.
7. Exécuter une recette de bout en bout sur 1 photo, puis 100 et 500. Valider reprise après interruption, annulation et absence de modification d'original.
8. Remettre les fichiers de code complets, migrations, fixtures, ressources, guides et installateur signé ou explicitement non signé pour test.

## Avant chaque livraison
- Format, lint, typecheck et tests ; SBOM, scan secrets/dépendances, vérification des licences.
- Versions, manifestes et hashes mis à jour ; aucune action destructive non confirmée.
- Aucun stockage de secrets en plaintext ; redaction des logs.
- Exécuter `scripts/check.ps1` et preuves de gates (doc 16).
- Une version installable par phase (doc 16). Tous les critères et exclusions visibles, aucune « version 2 » servant à écarter les fonctions requises ; ce qui nécessite clé ou modèle reste utilisable après configuration et correctement signalé.
