# 05 — Tera IdentityLock, politique fondamentale

## Promesse exacte
Améliorer la photographie sans réinventer les personnes. Le caractère fidèle concerne l'algorithme et les limites contrôlées, jamais une garantie mathématique générale de « l'identité préservée ». Une source floue, compressée ou minuscule ne contient pas tous les détails. Le logiciel peut refuser une amélioration, préférer le naturel ou demander une revue. Aucune identification nominative, aucune recherche de personne, aucune base de visages, pas de comparaison inter-personnes. Toute analyse porte sur la même image et ses candidats.

## Menace spécifique
Les restaurateurs génératifs inventent potentiellement texture, cils, dents, marques ou traits ; un enhancer global peut toucher le visage même si ce nœud se dit « upscale ». Les détecteurs peuvent manquer des visages, profils, personnes éloignées, visages sombres, enfants, occlusions. Un score de similarité seul peut ignorer une modification importante. Il faut donc une politique structurelle et conservatrice, pas un bouton marketing.

Le détail de ce qui est permis, par opération, mode et zone, est dans le [doc 19](19_MATRICE_OPERATIONS.md), qui fait foi. Les classes A à E citées ici y sont définies.

| Mode | Photométrie globale | Opérations spatiales sur zone protégée | Modèle génératif sur zone | Sortie |
|---|---|---|---|---|
| STRICT (défaut) | bornée, identique à référence | rééchantillonnage classique, plus débruitage et anti-blocs classiques uniformes et bornés ; pas de texture inventée, pas de remodelage | interdit | guard obligatoire ; classique complet si ambigu |
| PRO | bornée + retouche locale conservatrice explicitement choisie | débruitage/netteté classiques (classe B) bornés, pas d'altération géométrique | interdit (classes C et D) | contrôle renforcé, revue si dépassement/ambiguïté |
| RESTORATION | choisie | candidat restauré avec détails estimés | seulement consentement explicite individuel | revue obligatoire, provenance « reconstruction » |
| DOCUMENTARY (preset verrou) | correction globale tonalité/couleur modérée, crop visible | rééchantillonnage classique seulement, pas de suppression/ajout de contenu | toute IA interdite partout | audit, aucun contournement |

Ne jamais assimiler upscale neuronal à fidélité stricte sur zone faciale. Le masque englobe visage, oreilles, cheveux, pilosité, marques distinctives, cou/transition et marge adaptative ; si segmentation incertaine protéger tête entière ou image entière. Préserver carnation, texture, âge apparent, expression et morphologie. Pas de blanchiment automatique, lissage plastique, relissage capillaire, augmentation des yeux, modification nez/lèvres, body reshaping. Les corrections de WB/exposition peuvent naturellement changer couleur : distinguer transformation globale prévue et retouche de carnation inattendue.

## Algorithme de garde
1. Lire source orientée, produire baseline **B** par chaîne classique approuvée et transformation géométrique commune T ; toute correction uniforme autorisée (doc 19) y est reproduite, y compris le débruitage classique uniforme. Pour un RAW, B part du développement classique avec la recette courante. Baseline à taille finale, profondeur/espace déclarés. Pour Strict, règles limites calibrées ; valeurs hors politique rejetées.
2. Détection locale multi-échelle + zones manuelles. Le pack de detection doit être approuvé, testé diverses scènes. Résultat : liste de régions, état de couverture `CONFIRMED` / `RELIABLE` / `NONE_FOUND` / `UNCERTAIN` (définitions et traitement dans l'[ADR-12](../ADR/ADR-12-couverture.md)), masque protecteur M en coordonnées source. Marge liée à bbox, feather hors périmètre protégé. Toute photo humaine ambiguë ou détecteur indisponible/échec => full protection ; « aucun visage détecté » n'est pas preuve d'absence. Sans confirmation, l'image est traitée en « classique complet » : aucune IA, contrôle automatique, pas de revue. L'utilisateur peut confirmer les zones, ou l'absence de personne, photo par photo ou par groupe avant un lot.
3. Définir masque inner binaire, zone tampon et couronne transition ; en Strict l'intérieur **B** reste intact au sens de la chaîne approuvée. Générer un artefact ciblé pour le moteur tiers en occultant les régions protégées (ou travailler exclusivement en tuiles hors masque, avec halo borné). L'occultation remplace la zone par un remplissage neutre calculé depuis ses bords extérieurs, jamais par une version floutée du visage. L'influence de ce remplissage est exclue du résultat : la bande de transition couvre au moins le champ de vision qualifié du modèle, sinon α y vaut 0. Aucun modèle opaque ne voit le visage protégé dans Strict : si son opération exige l'image entière, l'opération est non autorisée (fallback classique image entière ou autre moteur). Pour cloud strict, upload du visage interdit même masqué si risque de fuite via metadata/thumbnail ; envoyer uniquement artefact autorisé et vérifier absence de données privées.
4. Obtenir candidate C hors masque. L'aligner sur la géométrie attendue ; rejeter si différente. Composer en calcul float linéaire : O = M*B + (1-M)*(B + α*(C-B) + g), où α dose le détail IA et g accorde le grain ([ADR-06](../ADR/ADR-06-composition.md)) ; zone inner M=1 exactement, feather et progression de α à l'extérieur. Gérer transparence et bord. Mesurer le raccord visage/fond ; s'il dépasse la cible, réduire α, jusqu'à 0 si nécessaire.
5. Guard de confiance distinct du moteur **et du worker qui compose** : la bibliothèque `export_guard`, dans le cœur Rust, relit B, M et O au format interne et vérifie coverage, hashes T et B/M, égalité pixel inner avant encodage (tolérance déterminée par formats et calcul ; idéal 0 en intermédiaire exact), absence d'altération à l'intérieur, transition, ratio, invariants de couleur. Vérifier résultat décodé après export avec tolérance codec calibrée ; JPEG lossy ne peut promettre identité binaire. Pas de transformations spatiales opaques après guard. Ne pas considérer un indice perceptuel comme garantie.
   **Un guard par rendu** : chaque fichier exporté (taille, cadrage, espace couleur, profondeur, filigrane) est un rendu distinct, dérivé du maître par des opérations classiques, avec sa propre baseline à sa propre taille et son propre verdict. Un simple redimensionnement du maître ferait entrer des pixels du fond dans le bord du visage : le rendu est donc **recomposé** après redimensionnement, O' = M'*R(B) + (1-M')*R(O), où R est le redimensionnement classique et M' le masque recalculé à la taille finale. Le guard compare O' à R(B) dans M'. Un filigrane qui recouvre une zone protégée est refusé, avec proposition d'un autre emplacement.
6. PRO : baseline + opérateur non génératif approuvé, bornes locales validées ; mesurer dérive couleur Delta E dans espace Lab via profil, distribution texture, bords et géométrie sur mêmes ROI. Landmark comparison facultative uniquement intra-image sans stockage embeddings ; si détection peu fiable, fallback classique ou revue. Utiliser métriques sur image alignée, pas sur différents zooms. Ne pas fixer un seuil biométrique universel. Seuils calibrés et versionnés sur jeu de validation, coût faux négatifs prioritaire.
7. RESTORATION : afficher sélection zone au 100 %, surligner détails estimés, confirmation distincte avant exécution et export ; aucune reconstruction faciale en batch silencieux. Chaque visage concerné revue manuelle ; source très faible = avertissement et possibilité de conserver original/zone.
8. Journal minimal : mode, policy version, IDs de régions éphémères, masque hash, verdict et reasons, runtime/model version, révision et synthèse. Pas d'embeddings, crops, landmarks privés dans catalogue/logs ; masque de protection local en artefact privé si nécessaire pour réouvrir recette, purge contrôlée.

## Autorisation centrale
- Le plan compile d'après capability déclarée + mode + classification réelle + consentement. Métadonnées de modèle non fiables sans registry approuvé.
- `PolicyDecision`: allow, deny, require_review, use_conservative ; raison structurée.
- API/MCP/preset ne peuvent pas changer mode par eux-mêmes. Changement par action UI explicite, nouveau snapshot, revalidation et annulation de consentements obsolètes. Verrou documentaire non affaiblissable dans la recette/documentary ; sortir du mode demande créer une nouvelle variante explicitement hors documentaire.
- Si verdict guard != pass, exporter impossible en Strict et en Pro jusqu'à candidat corrigé/validé selon politique. Review ne permet pas d'override un échec dur. Restauration exige signature utilisateur locale de revue sur hash du candidat (pas signature biométrique), confirmée dans une boîte native affichée par le backend ([ADR-04](../ADR/ADR-04-permissions.md)).
- La revue humaine est réservée aux cas où elle sert : Pro hors bornes, Restauration, ou demande de l'utilisateur. Un doute de détection ne crée pas de revue : il déclenche le classique complet.
- L'export ne prend que des résultats dont le guard est PASS, ou REVIEW accepté par l'utilisateur en Pro et en Restauration, avec recette/asset/hash/guard en base. Vouloir exporter un fichier arbitraire ou falsifier statut via UI est refusé.
- Si le visage est trop petit ou partiellement hors champ, ne pas augmenter confiance ; recommander conservation de toute zone. Détecteur indisponible => classique non génératif seulement, lock full image.

## Ce que fait la version 0.4
Décisions, seuils et mesures : [ADR-17](../ADR/ADR-17-modes-0.4.md). Aucune IA ne modifie une photo ; Restauration est refusée.

- **Strict** : sur une personne délimitée, chaque valeur est celle de la photo sans aucune retouche locale. Vérifié jusque dans le fichier PNG de 16 bits, la photo étant tournée, recadrée, agrandie ou réduite. Un JPEG est comparé avec une tolérance : sa compression change légèrement tous les pixels.
- **Pro** : l'écart de couleur et de détails sur les personnes est mesuré ; au-delà des seuils, le résultat attend un avis, lié à son empreinte et confirmé dans une boîte de Windows. Un rejet ne se rattrape pas.
- **Documentaire** : une opération interdite est refusée même si la demande est forgée ou glissée dans le catalogue. En sortir demande un accord et crée une étape « variante ». Rouvrir une variante moins protégée que celle que l'on quitte demande le même accord ; ses réglages repassent alors les bornes du jour.
- **Moteur hostile** : un faux moteur, réservé aux essais, déplace un visage, lisse une peau, change une seule valeur, ment sur la taille, l'empreinte ou le fichier, ou écrit un export aux pixels justes mais retourné, aux couleurs fausses ou localisé. Tout est refusé avant publication ; l'original et le catalogue lui sont fermés.
- **Provenance** : un rapport par résultat, et par fichier exporté si l'utilisateur le demande.

La comparaison des traits du visage, facultative en Pro (étape 6), n'est pas faite : aucune retouche locale de la 0.4 ne déplace un pixel.

## Contrôles pertinents
| Test | Attendu |
|---|---|
| I01 visage net, upscale extérieur | pixels inner du baseline identiques avant encodage ; aucun input visage au modèle |
| I02 foule, profils, noirs/peaux diverses, ombre, bonnet, cheveux, barbe | zones ou full mask ; pas de détection incertaine traitée automatiquement |
| I03 image très floue ou sans détecteur | pipeline conservateur complet ; pas d'inférence opaque sur personnes |
| I04 modèle tente changer géométrie des yeux ou bouche | rejet avant publication ; fichier source intact |
| I05 preset malveillant ou MCP exige mode restoration | deny backend, pas d'exécution |
| I06 modifications caméra/color grading global | calcul autorisé dans baseline ; drift local inattendu bloqué ou revue |
| I07 crop/rotation et tuiles | masques alignés avec T, halos hors inner, assertions après export |
| I08 portrait mini dans foule < taille fiable | full mask/élargissement zone, aucun détail inventé sur tête |
| I09 restaurer archive | consentement explicite + revue par image, synthèse enregistrée ; pas de batch auto |
| I10 annulation/panne/modèle indisponible | fail closed ; pas de bypass ; retry classique choisi |
| I11 JPEG encoder | read-back, différence codec bornée par protocole calibré, pas d'assertion bit-identique |
| I12 télémétrie/logs | aucun crop, coordonnées biométriques ou base d'empreintes ; aucun upload sans accord |
| I13 raccord visage/fond : portrait, groupe, nuit à haute sensibilité | aucun effet de collage visible à 100 % pour trois observateurs ; mesure de raccord sous la cible de l'ADR-06, sinon α réduit |
| I14 lot mixte paysages, portraits, foule, détecteur coupé en cours de lot | états de couverture corrects ; lot terminé sans intervention ; aucune IA sur `NONE_FOUND` non confirmé ni `UNCERTAIN` |
| I15 un maître exporté en trois tailles, dont une avec filigrane sur un visage | trois contrôles distincts ; deux fichiers publiés, le troisième refusé avec solution |

## Qualification humaine
Jeu d'essai consenti, diversifié : carnations foncées/claires, flash, soleil, nuit, cheveux bouclés/crépus/tresses, barbe, lunettes, personnes âgées, enfants avec autorisation spécifique ou images synthétiques, foule, mouvement, drone. Contrôleurs comparent à l'original à échelles équivalentes : yeux/dents/nez, traits du visage, teint, texture capillaire, signes distinctifs. Consigner verdict et incertitude ; calculer taux de défauts et taux de refus séparément. Gate de sortie : zéro violation hard dans cas de test critiques ; tout incident réel critique bloque le moteur concerné jusqu'à correction. Ne jamais généraliser à tous les visages hors corpus.
