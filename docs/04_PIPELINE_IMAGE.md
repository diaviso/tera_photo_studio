# 04 — Pipeline photographique non destructif

## Invariant
Les sources ne sont jamais modifiées. Tout résultat est un candidat jusqu'au contrôle final. Toutes les transformations ont un espace couleur, une précision, un domaine et une version déclarés ; ne pas traiter indistinctement RAW linéaire et JPEG gamma. Les opérations sur visages passent le garde du doc 05.

## Import et formats
| Entrée | Traitement | Conditions |
|---|---|---|
| JPEG/JPG, PNG, WebP | décodage validé, EXIF/orientation/ICC, alpha préservé si disponible | limites dimensions, pixel bomb, profils anormaux ; WebP animé refusé ; JPEG CMJN lu avec son profil intégré, refusé sinon |
| TIFF | 8/16 bits, RGB/grayscale, ICC ; première page seulement | CMJN lu avec son profil intégré, refusé sinon ; plans séparés, palette et nombres décimaux refusés ; les autres pages sont ignorées sans avertissement |
| RAW (CR2/CR3, NEF, ARW, RAF, DNG, ORF, RW2...) | LibRaw, identifier appareil et variantes, demosaic, WB, black/white levels | liste réelle dérivée du build ; appareil absent de la liste refusé, sauf DNG ([ADR-03](../ADR/ADR-03-formats.md)) |
| HEIF/HEIC | libde265, livré avec l'application ([ADR-26](../ADR/ADR-26-photos-iphone.md)) | format courant des iPhone ; transparent et HDR refusés avec leur raison |
| AVIF | module codec optionnel testé/licencié | ne pas prétendre support universel |
| PSD/PSB ou formats propriétaires | import composite uniquement si codec validé et droits | pas d'édition de calques ni de compatibilité ATN intégrale |

Normaliser l'orientation EXIF une seule fois ; coordonnées de masque dans espace upright source (0–1). Préserver profil d'entrée et journal ; si non présent, supposer sRGB pour formats standards en indiquant l'hypothèse ; RAW via profil de caméra validé ou profil générique explicitement nommé. Décode borné : probe format/magic bytes, dimensions, nombre de pages, metadata ; ne pas faire confiance à extension. Hash du fichier et contrôle taille/mtime avant job.

## Chaîne normative
1. Probe et métadonnées, consentement/politique, decode sécurisé, orientation.
2. RAW : black level, correction pixels chauds, white balance, demosaic, correction optique validée, profil caméra. Denoise RAW seulement si moteur conçu pour ce domaine. En 0.3, LibRaw retire le noir, applique la balance notée par l'appareil, dématrice (AHD, ou plus simple pour une vignette) et rend du sRGB linéaire 16 bits, sans éclaircir ; pixels chauds et aberration se corrigent ensuite, comme pour toute photo.
3. Convertir vers l'espace de travail : sRGB linéaire non borné, float32 ([ADR-02](../ADR/ADR-02-couleur.md)). Intermédiaires float32 pour calcul local, TIFF 16 bits ou format IPC lossless avec ICC ; ne pas réduire à 8 bits inutilement. Exception mesurée : l'agrandissement classique se calcule sur la courbe sRGB étendue ([ADR-14](../ADR/ADR-14-version-0.1.md)).
4. Détecter sujets/visages via pack approuvé ; ambiguïté => restrictions. Masques, référence protégée. Calculer géométrie/crop avec transform unique documentée.
5. Diagnostic : histogramme, pixels écrêtés, bruit approximatif, flou, compression, résolution, portrait, cohorte. Confiance et limites.
6. Correction couleur/optique, exposition (multiplication 2^EV en linéaire), tonemapping contrôlé, balance et courbe monotone, corrections globaux reproduites sur référence de protection.
7. Composition d'édition : masques, retouches locales, inpainting éventuel (hors zones protégées), débruitage/déblocage. Ordre précis par type : modèle denoise peut imposer espace et ordre ; déclarer et valider dans DAG.
8. Upscale/résolution sur candidat extérieur aux zones protégées ; baseline déterministe du visage et cheveux ; détail IA dosé et grain accordé pour éviter tout effet de collage ([ADR-06](../ADR/ADR-06-composition.md)).
9. Netteté adaptée à destination (clamp/edge protection), composition sûre, contrôle QC, rapport. Aucun traitement spatial après composition qui altère la zone protégée, à part encodage validé ou opération globale autorisée reproduite sur référence.
10. Produire chaque rendu demandé (taille, cadrage, filigrane) depuis le maître, avec sa propre référence et son propre contrôle ; transformer vers espace export via ICC ; dithering contrôlé pour 8 bits, encode et vérifier fichier relu, dimensions, masques et politique ; atomiquement publier.

### Ordre livré en 0.3
1. **Détail**, sur les pixels de la photo : points brillants isolés, aberration chromatique, voile, carrés du JPEG, bruit, contraste local, défloutage, netteté.
2. **Cadre** : rotation, miroir, perspective et recadrage en une seule transformation. Sans redressement ni perspective, les pixels sont recopiés.
3. **Lumière et couleur** : balance et exposition, contraste et tons avec la courbe de lumière, courbes rouge, verte et bleue, puis saturation, vibrance et mélangeur.
4. **Zones**, puis noir et blanc, virage partiel, table de couleurs, vignette, grain.
5. **Agrandissement** ou réduction, puis export.

La netteté passe donc avant l'agrandissement ; elle n'est pas encore adaptée à la destination (étape 9). L'aperçu, le moteur et le contrôle exécutent le même code. L'aperçu l'applique à une réduction de la photo : netteté, bruit et flou se jugent à 100 % ([ADR-16](../ADR/ADR-16-retouche-0.3.md)).

Preview et export suivent même recipe et algorithmes ; preview peut être réduit et indiqué, jamais présenté comme sortie finale. En 0.3, l'image est allégée pendant un geste ; l'image complète est demandée 0,16 seconde après le dernier changement. L'écran ne l'indique pas encore. Invalidation par revision+scale+viewport+color profile+mask hash+model version. Cache LRU et génération ID pour ignorer résultats obsolètes.

## Dimensions / upscale
Long côté 2K=2048, 4K=3840, 8K=7680, 16K=15360 pour presets photographiques de ce produit. Presets vidéo UHD 3840×2160 et 7680×4320 distincts, DCI 4096×2160 distinct. Indiquer sortie exacte, ne pas forcer 16:9. Pour fit : s=min(Wmax/W,Hmax/H) ou L/max(W,H), round avec min 1 ; fill implique recadrage affiché et choisi ; pad ajoute fond choisi ; résolution custom exige ratio lock par défaut. ×3 peut utiliser modèle ×4 puis resample une fois ; ×8 composition prudente ou moteur natif, signaler chaîne. **Agrandir seulement (`upscaleOnly`, actif par défaut)** : si l'image atteint déjà la cible, l'étape est sautée et le rapport l'indique (« déjà au-dessus de 4K »). Une photo de 24 MP fait environ 6000 px de long : « 4K » n'y change rien et « 8K » l'agrandit de 1,28 seulement. Réduire est le rôle du profil d'export. Empêcher double upscale. DPI = metadata d'impression, pas de pixels créés. Exemple 3000×2000 -> long côté 4K 3840×2560, pas 3840×2160 sans crop. Vérifier hauteur/largeur >0, multiplication checked, limite configurable (départ : 250 mégapixels), mémoire et limites du format (WebP 16 383 px, JPEG 65 535 px par côté, TIFF classique 4 Gio). Exemple refusé par défaut : 6000×4000 en ×8 donne 1536 mégapixels.

| Mode | Stratégie |
|---|---|
| Fidélité (**livré en 0.1**) | Lanczos 3 dans le domaine perçu, dépassement limité à 25 % ([ADR-14](../ADR/ADR-14-version-0.1.md)), aucun détail synthétique |
| Détail équilibré | moteur SR approuvé, détails estimés, protection visage obligatoire |
| Restauration | synthèse explicitement indiquée, review, jamais auto en documentaire |
| Graphisme | moteur texte/illustration seulement si image classée ou choisi, préserver alpha |
| Comparer | variantes indépendantes, sélectionner sans fusion automatique |

### Légendes (IPTC, XMP), depuis la 0.9
- **Lu** : titre, description, auteurs (8), droits et mots-clés (64), dans le bloc IPTC (JPEG, TIFF) et le bloc XMP (JPEG, PNG, TIFF, WebP). Le XMP passe d'abord ; l'IPTC, puis l'EXIF, complètent ce qui manque.
- **Prudence** : 1 Mio par bloc au plus, 64 niveaux de XML, aucune définition de type ni entité autre que les cinq du XML. Un bloc douteux est ignoré, jamais la photo.
- **Écrit** : à l'export, un XMP neuf ne contient que ces cinq informations. Le bloc d'origine n'est jamais recopié : ni position, ni historique de retouche n'y passent. « Tout retirer » n'écrit rien. L'IPTC n'est pas réécrit.
- L'original n'est jamais modifié, et un mot-clé ne devient une étiquette que sur demande.

### Images d'imprimerie (CMJN), depuis la 0.9
Une image à quatre encres n'a pas de couleur certaine sans son profil. Elle n'est lue que si un profil CMJN utilisable y est joint ; un JPEG doit aussi porter le marqueur Adobe, qui dit que ses valeurs sont enregistrées à l'envers. Sinon elle est refusée avec sa raison : aucune conversion au hasard. L'export reste en RVB.

### Moiré de couleur, depuis la 0.9
`moire` moyenne la couleur sur les vagues d'environ 24 pixels au plus, et s'arrête aux vrais contours de couleur. La clarté ne bouge pas : un moiré gris reste. Un trait de couleur de quelques pixels peut pâlir. Zéro par défaut, indisponible si une personne est protégée ([doc 19](19_MATRICE_OPERATIONS.md)).

## Opérations et paramètres de base (domaines à calibrer)
exposure_ev [-5,5], temperature_kelvin [2000,15000] pour RAW, temperature_shift [-100,100] relatif pour les images déjà développées, jamais les deux ; tint [-100,100] normalisé ; contrast/highlights/shadows/whites/blacks/saturation/vibrance [-100,100] ; curve points [0,1] triés x unique, 2 à 32 points ; HSL 8 secteurs Hue [-180,180] sat/luma [-100,100] ; sharpen amount [0,1], radius_px [.3,4], threshold [0,1] ; denoise luma/chroma [0,1] ; moire [0,1] ; deblock [0,1] ; deblur [0,1] ; hot_pixels et chromatic_aberration oui/non ; monochrome (poids rouge, vert, bleu [-2,2]) ; lut (profil et dosage [0,1]) ; crop rect normalisé, rotation [-180,180], perspective verticale et horizontale [-100,100] ; vignette [0,1] et grain optionnel seed ; mask feather [0,1] ; local_contrast [-100,100] ; dehaze [0,1] ; split_tone (teinte 0–360 et saturation 0–100 pour ombres et hautes lumières, balance [-100,100]) ; auto_exposure_max_ev [0,2]. Les noms de paramètres s'écrivent en snake_case dans les recettes et presets ; les domaines ci-dessus sont appliqués par les contrats ([doc 11](11_CONTRATS_TECHNIQUES.md)). Zones : 1 à 16 par photo, au pinceau, en dégradé ou en ovale ; chacune règle exposition, contraste, hautes lumières, ombres, température relative, teinte et saturation. Bornes réduites selon le mode : [doc 19](19_MATRICE_OPERATIONS.md). Clamping UI et backend ; unités explicites, valeurs neutres, preview + tests. Calibration de paramètres par opérations réelles ; pas de slider placebo.

Corrections avancées : histogramme RGB/luma selon profil de visualisation ; balance pipette selon point neutre défini, zones écrêtées exclues ; moiré/aberration optique par profil ou réglage manuel testés ; correction hot pixels par algorithme local et non sur visage protégé si risque. Nettoyage manuel clonage/healing source autorisée, segmentation assistée, inpainting optionnel avec review. Portrait Pro uniquement photométrique et texture limitée, pas liquify, morphing ou smoothing extrême.

## Color management et écrans
Tester la gestion ICC de bout en bout sous WebView2 ; si gestion native divergente, fournir preview transformée dans sRGB avec déclaration « aperçu sRGB » et soft proof estimatif. Aucun écran n'est supposé calibré. Ne pas appliquer LUT sRGB en linéaire sans conversion ; LUT : appliquée aux valeurs sRGB encodées, interpolation tétraédrique ([doc 10](10_PRESETS_ET_COLORIMETRIE.md)). Débordement gamut : alerte et rendering intent choisi. Préserver alpha (prémultiplication/déprémultiplication maîtrisée), transparence, lignes droites. TIFF 16-bit : vérification read-back sur valeurs test ; JPEG seulement 8 bits standard, ne jamais afficher 16 bits JPEG.

## QC
Vérifier résultat décodable, taille, ICC, orientation, alpha, non corruption, non clipping excédentaire, halos/ringing, incohérence tuilage, absence d'artefacts visage. Mesures PSNR/SSIM seulement avec vérité terrain alignée ; perceptual/local sans référence = indicateurs, pas certification. Rejet si erreur dure. Candidate review si confidence inconnue. Export provenance opérations (versions, seed, dimensions, guard verdict) sans identifiants biométriques.
