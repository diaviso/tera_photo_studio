# 02 — Direction artistique et design system « Spectral »

## Intention
Studio de création calme et précis ; l'image possède la plus grande surface. Original, contrasté, léger, ni imitation d'une application existante ni dashboard SaaS rempli de cartes. Navigation stable, transitions discrètes, contrôle pro accessible. Ton éditorial français simple. Pas de faux graphiques, hero décoratif ni badges marketing inutiles. Prioriser l'information actionnable.

Le titulaire a demandé le 24-12-2026 une application plus agréable, plus colorée et plus animée. La couleur et le mouvement ont donc un rôle précis : dire quelle action est en cours, où elle en est et quand elle est finie.

## Tokens
| Token | Sombre (défaut studio) | Clair |
|---|---|---|
| canvas | #0B0E13 | #F0F2F5 |
| surface | #141920 | #FFFFFF |
| elevated | #1B232D | #F7F8FB |
| border | #303A47 | #CCD4DF |
| text | #F2F5F8 | #17212C |
| muted | #AAB5C4 | #47586A |
| accent | #80E4D5 | #006D62 |
| accent-wash | #183C39 | #D7F3EE |
| import, import-wash | #7DB4FF, #1A2C47 | #1D5FB8, #DFEAFB |
| upscale, upscale-wash | #80E4D5, #183C39 | #006D62, #D7F3EE |
| export, export-wash | #C3A6FF, #2E2648 | #6B3FC4, #ECE4FB |
| stage (derrière les vignettes) | #1C1C1C | #DEDEDE |
| danger | #FF858E | #B32434 |
| warning | #FFD47D | #825000 |
| success | #86D7A1 | #146C3B |
| focus | #90B9FF | #1D57A8 |

Valider contraste WCAG AA pour chaque combinaison texte/fond et contrôle. Couleur jamais seule pour statut : un mot ou une icône l'accompagne. Photo sur fond neutre, sans effet teinte autour ; au choix noir #121212, gris #777777 ou blanc.

**Une couleur par action** : bleu pour importer, turquoise pour agrandir, violet pour exporter. Elle suit l'action partout : bouton, onglet, barre d'avancement, anneau, coche de fin. Une nouvelle famille d'actions reçoit sa couleur ici avant d'être codée.

**Dégradé** : réservé au logo, à l'accueil, aux boutons principaux et à ce qui travaille. Jamais autour d'une photo.

Typo : police localement installée/bundlée avec licence (Inter ou équivalent OFL), fallback Segoe UI. Titres 26/32 et 20/28, corps 14/22, labels 12/18 min avec zoom DPI, chiffres tabulaires. UI pro plutôt dense mais lisible ; taille 13 minimum sur contrôles principaux. Échelle spacing 4, 8, 12, 16, 24, 32, 48 ; rayons 6 (champs), 10 (panneaux), 14 (dialogues). Ombres légères, focus 2 px offset 2. Icônes linéaires cohérentes (bibliothèque licence vérifiée), texte pour les actions critiques.

## Enveloppe bureau
- Barre titre native/intégrée validée (système minimise/maximise/close, zone drag limitée), 44 px ; nom projet, état sauvegarde, file et aide. Ne pas remplacer les actions Windows sans équivalent.
- Rail gauche 64 px réduit / 216 px développé, icône+label : Bibliothèque, Studio, Lots, Workflows, Modèles, Intégrations, Paramètres. Route réelle, pas modale.
- Zone centrale flexible ; inspecteur 304–360 px réglable/collapsible ; filmstrip 112 px, toolbar 44–48 px, barre statut 28.
- Cibles de référence 1440×900, 1920×1080, 1280×720 ; à 1024×600 les panneaux se replient en vues dédiées, toutes fonctions disponibles. Mesurer espace réel après DPI. Minimum 1024×600 logique ou afficher assistance de taille ; jamais viewport coupé.
- Galerie virtualisée, grille min 160 px ; mode liste détaillé ; drag/drop multi-selection avec focus.
- Workspace Studio : toolbar non encombrée ; histogramme et sections en inspecteur ; actions essentielles visibles, mode Expert expose sections avancées. Pas d'overlay cachant la photo.

## Composants
| Composant | Comportement |
|---|---|
| Button / split button | primary/secondary/quiet/danger ; états idle, hover, focus, pending, disabled raison |
| Command palette | recherche de commandes et routes, clavier, pas d'exécution destructive immédiate |
| NumberSlider | gradient neutre, entrée exacte, reset, clavier, double-clic reset, borne et unité ; drag preview débouncé, commit fin |
| PhotoTile | ratio fixe, miniature, statut lisible, rating, checkbox, raccourci contexte ; jamais altérer le fichier |
| ComparisonCanvas | zoom/pan synchronisés, split accessible, sélection version, repère de source et mode |
| IdentityStatus | bouclier + texte Strict/Pro/Restauration/Documentaire ; états zones protégées / protection complète / à confirmer / rejeté / revue ; pas de badge « certifié » |
| CoverageGrid | grandes vignettes des photos sans personne détectée ; retirer celles qui en contiennent, confirmer le reste ; loupe et clavier |
| InspectorSection | groupe repliable, valeur neutre, reset section, snapshot, keyboard |
| Timeline | liste de révisions, diff de paramètres, rollback non destructif |
| ProgressRow | étape + poids ou indéterminé, durée mesurée, pause/annuler/retry ; pas de faux ETA |
| Toast inline | info non critique auto-disparaît avec alternative historique ; erreur durable avec action |
| EmptyState | action unique importer/installer/créer ; pas de graphismes inutiles |
| Dialog | danger/choix système/consentement seulement ; focus trap, annuler, retour focus |
| DataTable | tri stable, colonnes redimensionnables, pagination, rôle accessible |
| GraphEditor | port typé, aperçu connexion, erreurs de compilation ancrées, clavier alternatif formulaire |
| ProviderCard | état, capacités, clé masquée, coûts inconnus explicites, tester, désactiver |
| ModelCard | poids, taille, licence, compatibilité, version, état installation, actions réelles |

## Motion
Entrée pages 160–220 ms opacity + déplacement max 8 px ; panels 180 ms, easing cubic-bezier(.2,.8,.2,1). Comparateur à 60 fps cible ; pas d'animation de preview pendant conversion. 

| Moment | Ce que l'on voit |
|---|---|
| Changer d'écran, ouvrir une photo | fondu enchaîné ; la vignette grandit jusqu'à sa place |
| Import, agrandissement, export | étapes réelles, anneau et compteur ; l'activité reste visible dans le rail sur tous les écrans |
| Résultat prêt | le volet se dévoile une fois, puis se manipule à la main |
| Fin d'un travail | coche dessinée ; si l'on regarde un autre écran, un message avec « Voir » |
| Zoom | mouvement continu, interrompu dès que l'on reprend la main |

Durées : 120, 200 et 420 ms. Skeleton uniquement si chargement réel ; pas de parallax dans le studio, pas de transition qui bloque l'édition. Animations de progress selon données réelles. Respect Windows Reduced Motion et préférence interne : transition instantanée ou simple opacity. Annuler animations lors de navigation ; pas de layout shift.

## Clavier
Ctrl+O import, Ctrl+Shift+O dossier, Ctrl+Z / Ctrl+Y historique, Ctrl+S sauvegarde recette, Ctrl+E export, Ctrl+K commandes, E Studio, G Bibliothèque, 0 fit, 1 100 %, espace pan maintenu, P aperçu A/B, [ ] taille pinceau, 1–5 étoiles seulement en galerie, Esc annule outil, Tab focus et replis, Delete retire du catalogue avec confirmation. Pas de conflit touches quand champ texte actif ; raccourcis personnalisables, détection collision. Navigation lecteur écran avec noms explicites, statut annoncé mais pas spam des étapes.

## Qualité visuelle à livrer
L'essai `tools/python/ui/parcours.py` photographie l'application réelle et refuse tout texte coupé. Faire des captures réelles à 3 tailles et 2 thèmes pour chaque vue clé, données de test réalistes autorisées. Vérifier zoom, segmentation, libellés longs FR/EN, absence de débordement et clipping. Aucun asset de concurrence ni photo sans droit. Échantillons : portraits et reportages d'Afrique et d'ailleurs, nature/architecture, archives licenciées, diversité de carnations. Les contrôles doivent fonctionner et être accessibles, pas seulement beaux.
