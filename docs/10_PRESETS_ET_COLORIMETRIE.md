# 10 — Color Lab, presets, actions et workflows prêts à implémenter

## Principes
Presets = paramètres interprétables et versionnés, pas copie de fichier ATN, profil LUT payant ou recette propriétaire. Les profils créatifs évoquent une intention photographique ; pas d'affirmation que le capteur Canon devient Sony, ni reproduction d'une science couleur commerciale. Création de profils à partir de chart de couleurs capturée sous illuminants connus, cible référencée/licenciée, fit matrix/TRC/LUT avec validation indépendante Delta E et gamut. Permettre import ICC/.cube licites, l'utilisateur garde droits ; `.cube` depuis la 0.3, ICC pour l'épreuve depuis la 0.9. Profil natif RAW distinct de look créatif. L'export documente le profil appliqué. Import XMP limité aux champs documentés et mappés ; lister champs non pris en charge, pas de parsing exécutable ATN ni de compatibilité totale promise.

## Presets originaux de départ
Les paramètres suivants sont **points de départ de conception** (valeurs normalisées UI du doc 04), à calibrer sur corpus ; pas un rendu garanti. Appliquer via interpolation d'intensité 0–100 % pour paramètres compatibles ; non compatibles (mode, résolution, workflow) ne s'interpolent pas. Strict hérité.
| ID / nom | Exposition / contrast / hautes lum. / ombres | Couleur & détail | Usage |
|---|---|---|---|
| natural-01 Naturel fidèle | auto EV borné ±0.75 ; +5/-8/+8 | sat 0, sharpen hors zones protégées 0.1 | défaut |
| reportage-01 Reportage net | +0.1/+8/-12/+10 | vibrance +4, peau neutre, débruitage uniforme borné si bruit mesuré | médias |
| institution-01 Institutionnel | auto ±0.5/+4/-10/+7 | WB mesuré, teintes neutres, mode Documentaire | institutions, cérémonies |
| studio-01 Studio lumineux | +0.1/+6/-8/+8 | blancs contrôlés, couleurs neutres, pas de lissage | portraits |
| daylight-01 Clarté moderne | 0/+8/-10/+5 | contraste local seulement sans personne (doc 19), couleurs naturelles | rendu numérique détaillé |
| warm-01 Portrait chaleur douce | 0/+3/-8/+8 | WB relatif léger si cohérent, saturation +2 | studio |
| landscape-01 Paysage précis | 0/+9/-12/+10 | vibrance +6, optique validée, sharpen hors zone | paysage |
| cinema-01 Cinéma doux | 0/-5/-15/+7 | split tone subtil, courbe film originale, grain optionnel off | créatif |
| drone-01 Aérien clair | auto ±0.5/+8/-8/+10 | voile atmosphérique seulement sans personne (doc 19), détails hors personnes | drone |
| archive-01 Archive fidèle | auto ±0.5/0/-5/+5 | réparation de poussières au pinceau hors zones protégées, pas de recoloration auto ; mode Strict | archives |
| mono-01 Monochrome éditorial | 0/+8/-10/+8 | mix RGB vers luma calibré, tone curve | N&B |
| lowlight-01 Nuit naturelle | auto ±0.5/+3/-8/+8 | débruitage chroma/luma uniforme et borné, pas éclaircissement extrême | basse lumière |

La portée (zone protégée ou non) n'est jamais écrite dans un preset : elle vient de la matrice du doc 19. Preset parameters doivent passer schema ; valeurs auto nécessitent source métrique et trace ; si opérateur pas disponible, déclarer skip ou erreur selon obligatoire et prévisualiser. Neutralité : intensité 0 = pas de changement compatible. Mode documentaire interdit suppression, reconstruction et retouches locales de personnes.

## Workflows slash
| Commande | Chaîne proposée | Mode |
|---|---|---|
| /4KUpgrade | analyse → protection → corrections conservatrices → long côté 3840, agrandir seulement → IA dosée hors zones si disponible → QC | Strict |
| /8KUpgrade | idem 7680, avertissement stockage et source faible | Strict |
| /16KUpgrade | idem 15360, budget matériel affiché ; détails estimés signalés | Strict |
| /IdentityLock | protection + baseline + revue zones ambiguës | Strict |
| /StudioQuality | studio-01 + retouche lumière/couleur + upscale choisi | Strict |
| /ProfessionalPortrait | correction globale + Pro option explicite avec limites | Strict défaut |
| /InstitutionalPhotography | institution-01 + profil documentaire → JPEG web/TIFF | Documentary |
| /DroneEnhance | drone-01 + optique + SR local hors personnes | Strict |
| /OldPhotoRestoration | archive fidèle + réparation manuelle ; reconstruction option explicite individuelle | Strict défaut |
| /LowLight | analyse bruit/exposition + débruitage uniforme borné, exposition adaptée | Strict |
| /BatchMatch | cohortes, image référence, sync sélective + sample | Strict |
| /PrintReady | ICC cible, dimensions, DPI metadata, TIFF 16 bit et soft proof estimatif | Strict |

## Format .terapreset (JSON)
Champs obligatoires : schemaVersion, id, name, author, description utile, license, intent, compatibleAppVersion, parameters, intensityInterpolatableKeys, requiredCapabilities, policy="inherit", createdAt, version. Rejeter unknown fields sensibles et URLs de téléchargement ; pas de mode override ; signature optionnelle pour catalogue éditeur, import utilisateur toujours non exécutable.
Exemple paramètres :
```json
{"schemaVersion":1,"id":"natural-01","name":"Naturel fidèle","author":"TeraPhoto Studio","description":"Correction légère et fidèle pour tout type de photo.","license":"TeraPhoto presets","intent":"natural","compatibleAppVersion":1,"parameters":{"auto_exposure_max_ev":0.75,"contrast":5,"highlights":-8,"shadows":8,"saturation":0,"sharpen_amount":0.1},"intensityInterpolatableKeys":["auto_exposure_max_ev","contrast","highlights","shadows","saturation","sharpen_amount"],"requiredCapabilities":["classic.color","classic.sharpen"],"policy":"inherit","createdAt":"2026-12-23T00:00:00Z","version":1}
```
Licence preset réelle à décider par titulaire avant distribution ; libellé ci-dessus illustratif. Export fichier, import preview, diff, conflits ID/version et duplicate, rollback.

### Rendus, livrés en 0.6 (F31)
Quatre styles de plus donnent un caractère d'ensemble : neutre, diapositive, négatif doux, presse en noir et blanc. Ils sont dessinés pour TeraPhoto Studio. Aucun ne prétend imiter un appareil, un capteur ou une pellicule de marque. Pour une série, le report applique le même rendu à toutes les photos choisies ; les séries accordées règlent ensuite les écarts de lumière.

### Commandes rapides, livrées en 0.6
- Onze commandes ouvrent un enchaînement livré ; elles ne le lancent pas à l'aveugle. `/BatchMatch` ouvre les séries proposées dans la bibliothèque, où l'on choisit la photo de référence.
- `/PrintReady` écrit un TIFF 16 bits en sRVB. L'épreuve à l'écran avec le profil de l'imprimeur se fait dans l'onglet Exporter du Studio (0.11). Le fichier n'est pas converti vers ce profil.
- **Finesse d'impression** : tout export JPEG, PNG ou TIFF annonce 300 points par pouce. C'est une indication pour la mise en page : aucun pixel ne change.
- `/ProfessionalPortrait`, `/DroneEnhance` et `/OldPhotoRestoration` n'ont ni retouche locale des personnes, ni correction d'optique, ni reconstruction.

### Styles, livrés en 0.6
« Style » est le nom d'un preset à l'écran.
- **Point de départ** : un style part des réglages d'avant lui, jamais du style précédent. Les réglages qu'il ne nomme pas ne bougent pas.
- **Dosage** : 0 % ne change rien. Les nombres vont des réglages de la photo à ceux du style. Une courbe, un virage partiel ou un noir et blanc ne se dosent pas : ils s'appliquent dès 1 %.
- **Protection** : la politique passe après le style. Ce qu'elle ramène à une borne est annoncé.
- **Lumière d'un RAW** : si sa température est déjà réglée en kelvins, le décalage du style est laissé de côté et l'écran le dit.
- **Styles personnels** : la retouche du moment, sans cadrage, ni zones, ni température en kelvins. 500 au plus.
- **Fichier** : rien sur l'utilisateur n'y est écrit. Une table de couleurs n'y est pas jointe. À l'import, un cadre, une zone, un mode ou une adresse font refuser le fichier. Un identifiant déjà pris pour un autre contenu en reçoit un nouveau : rien n'est remplacé.
- **Report** : un style, ou la retouche d'une photo, se donne à une sélection. Chaque photo garde ses bornes ; une annulation rend tout, sauf aux photos retouchées depuis.
- **Pas fait** : optique, réparation, grain et balance des blancs mesurée des styles du tableau. Un style ne contient que ce que l'application sait calculer.

## Tables de couleurs `.cube`, livrées en 0.3
- **Fichiers acceptés** : 3D de 2 à 129 pas, ou 1D jusqu'à 65 536 lignes, avec `DOMAIN_MIN` et `DOMAIN_MAX`. 32 Mio au plus par fichier, 100 fichiers par import. Un mot inconnu, un nombre non fini ou une table incomplète sont refusés. Rien n'est téléchargé.
- **Calcul** : la table reçoit et rend des valeurs sRGB encodées, par interpolation tétraédrique. Une table neutre ne change rien. Elle s'applique après le noir et blanc et le virage partiel, avec une force de 0 à 100 %.
- **Peau** : l'écart moyen sur dix teintes de référence est mesuré à l'import. Au-delà de 5, l'écran prévient ; il n'interdit rien ([doc 19](19_MATRICE_OPERATIONS.md)).
- **Limite** : une table faite pour des images vidéo « log » ou linéaires donnera de fausses couleurs. L'application ne sait pas le reconnaître.
- Une table retirée de la liste reste gardée tant qu'une photo s'en sert.

## Épreuve à l'écran et profils ICC, livrés en 0.9
- **Épreuve** : la photo s'affiche avec les couleurs qui resteront dans le fichier. Pour sRGB, Display P3, Adobe RGB et ProPhoto, c'est le calcul de l'export lui-même. « Estimation » reste écrit sur la photo.
- **Couleurs perdues** : peintes en magenta à l'écran, jamais dans le fichier. Pour un espace de l'application, ce qui sort de ses limites ; pour un profil importé, un écart d'au moins 4 entre la couleur demandée et la couleur rendue (OKLab × 100, la clarté comptant pour moitié), seuil choisi par calcul ◆.
- **Profils acceptés** : écran RVB, imprimante RVB ou CMJN, ICC versions 2 et 4, moins de 16 Mio, à matrice et courbes ou à tables dans les deux sens. Le cœur contrôle l'en-tête et la table des balises ; seul le moteur isolé ouvre le profil, avec Little CMS. Rien n'est téléchargé, aucun profil n'est livré.
- **Intentions** : la couleur la plus proche (colorimétrique relative, avec point noir ajusté) ou tout adoucir (perceptive), si le profil la prévoit.
- **Limites** : ni la teinte du papier ni la profondeur du noir ne sont imitées ; l'affichage est en sRGB ; l'écran n'est pas étalonné. L'export ne convertit pas vers un profil importé.

## Profils export
Web JPEG sRGB, long edge 2048 ou 3840 choisi, qualité 88 (60 à 100 dans l'écran : en dessous, le contrôle du fichier ne prouverait plus rien), GPS retiré ; Réseaux jpg/png ratio 1:1/4:5/16:9/9:16 avec crop manuel obligatoire ; Archive TIFF RGB 16 bit + ICC sans resize par défaut ; Transparence PNG ou WebP, ce dernier sans perte seulement ([ADR-03](../ADR/ADR-03-formats.md)) ; Print TIFF 300 DPI metadata + taille px correspondant aux cm/pouces entrés, profil utilisateur, gamut warning ; planche contact PDF/PNG selon moteur approuvé, titre projet, miniature + nom/notes sans donnée sensible. Nommage token {stem}_{preset}_{width}x{height}_{index}, sanitiser noms Windows réservés, collisions déterministes.
