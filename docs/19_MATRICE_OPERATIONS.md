# 19 — Matrice des opérations, des modes et des zones

Ce document fait foi pour savoir **ce qui est permis, où et dans quel mode**. Le doc 05 explique pourquoi. Le backend applique cette matrice à partir d'une table versionnée (`policyVersion`) ; l'interface ne fait que l'afficher.

Les valeurs marquées ◆ sont des **valeurs de départ**. Elles s'appliquent telles quelles dès P1 et ne changent que par ADR, après mesure sur corpus.

## Classes d'opérations
| Classe | Définition vérifiable | Exemples |
|---|---|---|
| A — ponctuelle | chaque pixel de sortie dépend seulement du même pixel et de réglages communs | exposition, balance des blancs, courbes, HSL, LUT, virage partiel, noir et blanc |
| B — spatiale classique | dépend des pixels voisins, sans aucun poids appris | agrandissement Lanczos, débruitage classique, netteté, anti-blocs, voile atmosphérique |
| C — apprise fidèle | réseau entraîné uniquement à reproduire l'original (perte de type L1/L2), sans perte adverse, diffusion ni dictionnaire de visages | modèle d'agrandissement « fidélité » |
| D — apprise générative | toute autre IA : GAN, diffusion, dictionnaire ; **et tout modèle dont l'entraînement n'est pas établi** | PULSE, Real-ESRGAN, GFPGAN |
| E — modification du contenu | ajoute, retire ou remplace un élément | nettoyage, clonage, remplissage, fond remplacé, recolorisation |

« Génératif » dans les autres documents signifie classe D. « Opaque » signifie classe C ou D. Une opération sans classe est refusée.

## Portée
- **Uniforme** : mêmes réglages sur toute l'image, donc appliquée aussi à la référence B.
- **Locale** : limitée par un masque ou un pinceau.
- **Zone protégée** : intérieur du masque IdentityLock. En « classique complet » (ADR-12), toute l'image est zone protégée.

## Matrice
| Opération | Classe | STRICT, zone protégée | STRICT, hors zone | PRO, zone protégée | RESTAURATION, zone protégée | DOCUMENTAIRE, partout |
|---|---|---|---|---|---|---|
| Lumière et couleur uniformes | A | oui, bornée | identique | oui | oui | oui, bornée |
| Noir et blanc | A | oui, tracé | identique | oui | oui | oui, tracé |
| Lumière et couleur locales | A | non | oui | oui, bornée ◆ (ci-dessous) | oui | non |
| Vignettage optique corrigé par profil | A | oui | identique | oui | oui | oui |
| Vignette créative | A | oui, uniforme | identique | oui | oui | non |
| Recadrage, rotation, profil optique | géométrie | oui, commune à B | identique | oui | oui | oui, indiqué |
| Perspective manuelle | géométrie | étirement ramené à 3 % ◆ | identique | ≤ 5 % ◆ | ≤ 5 % ◆ | non |
| Agrandissement ou réduction classique | B | oui | oui | oui | oui | oui |
| Pixels chauds, aberration chromatique | B | oui | oui | oui | oui | oui |
| Débruitage classique uniforme | B | luma ≤ 0,35 ◆, chroma ≤ 0,60 ◆ | identique | luma ≤ 0,50 ◆, chroma ≤ 0,80 ◆ | oui | non |
| Anti-blocs uniforme | B | ≤ 0,30 ◆ | identique | ≤ 0,50 ◆ | oui | non |
| Netteté | B | non | ≤ 0,20 ◆ si zone protégée | ≤ 0,15 ◆ | ≤ 0,30 ◆ | non |
| Défloutage classique | B | non | ≤ 0,30 ◆ | ≤ 0,20 ◆ | ≤ 0,30 ◆ | non |
| Contraste local, voile atmosphérique | B | non | indisponible si zone protégée | non | non | non |
| Moiré de couleur | B | non | indisponible si zone protégée | non | non | non |
| Grain créatif | B | non | non si zone protégée | oui, uniforme | oui | non |
| Agrandissement ou débruitage IA fidèle | C | **non** | oui, dosé (ADR-06) | non en 1.0 | oui, avec consentement | non |
| Agrandissement IA génératif | D | **non** | oui, dosé et signalé | **non** | oui, avec consentement | non |
| Restauration de visage | D | **non** | sans objet | **non** | oui, visage par visage, avec revue | non |
| Réparation de poussières et rayures, au pinceau | E | **non** | oui, sur masque choisi à la main | **non** | oui, avec revue | non |
| Nettoyage, remplissage, fond remplacé | E | **non** | oui, sur masque choisi à la main, jamais automatique | **non** | non | non |
| Recolorisation | E | non | non si zone protégée | non | oui, avec revue | non |
| Remodelage, lissage de peau, agrandissement des yeux | — | jamais | jamais | jamais | jamais | jamais |
| Filigrane | rendu | non | oui | non | non | oui, hors zone, indiqué |

Hors zone, PRO et RESTAURATION suivent la colonne « STRICT, hors zone », avec les domaines complets du doc 04 pour la classe A. Pour la classe B, netteté et défloutage gardent leurs bornes hors zone, 0,20 et 0,30 ◆, tant que la fiabilité du masque n'est pas mesurée ([ADR-17](../ADR/ADR-17-modes-0.4.md)). RESTAURATION sur un visage exige toujours le consentement et la revue du doc 05. Une opération « oui » reste soumise au contrôle final.

## Bornes des réglages uniformes ◆
| Réglage | STRICT avec personne ou couverture non confirmée | DOCUMENTAIRE |
|---|---|---|
| Exposition | ± 2 EV | ± 1 EV |
| Contraste | ± 40 | ± 20 |
| Hautes lumières, ombres, blancs, noirs | ± 60 | ± 30 |
| Saturation, vibrance | ± 25 | ± 10 |
| Balance des blancs | ± 1500 K autour de la valeur d'origine ou mesurée | ± 800 K |
| HSL, teinte / saturation / luminance | ± 10 / ± 25 / ± 25 | indisponible |
| Virage partiel | saturation ≤ 15 | indisponible |
| LUT importée | écart moyen de carnation mesuré ; l'écran prévient au-delà de 5 ◆ | indisponible |

### Précisions du mode Strict, appliquées depuis la 0.3 ◆
| Réglage | STRICT avec personne ou couverture non confirmée |
|---|---|
| Teinte (vert – magenta) | ± 30 |
| Balance des blancs, photo déjà développée | − 32 à + 51 sur l'échelle du curseur, soit ± 1500 K autour de la lumière du jour |
| Balance des blancs, RAW | ± 1500 K autour de la lumière notée par l'appareil, sans sortir de 2000 à 15 000 K ; si l'appareil n'a rien noté, comme une photo déjà développée |
| Exposition et exposition automatique | se partagent les 2 EV : l'automatique reçoit au plus ce que l'exposition laisse |
| Courbes | écart de 0,15 au plus avec la droite, sur une échelle de 0 à 1 ; une courbe trop forte est adoucie, ou retirée si cela ne suffit pas |
| Zones locales | aucune tant qu'une personne peut être présente |
| Netteté, défloutage, contraste local, voile, moiré, grain | fermés, pour la même raison |
| Recadrage, rotation, miroir, noir et blanc, vignette, points brillants isolés, aberration chromatique | sans borne propre |

Avant la 0.4, aucun visage n'est détecté : toute la photo est donc zone protégée. Ces bornes tombent quand l'utilisateur dit qu'il n'y a personne ; s'il revient sur sa réponse, la retouche y est ramenée par une nouvelle étape. Le cœur les applique à toute recette ([ADR-16](../ADR/ADR-16-retouche-0.3.md)).

**Comportement de l'interface :** un curseur s'arrête à la borne et explique pourquoi (« Limité en mode Strict pour préserver le teint »). Un preset hors borne est ramené à la borne et l'écart est listé. Rien n'est réduit en silence. Sans personne et avec couverture `CONFIRMED`, les domaines complets du doc 04 s'appliquent.

**Ce que fait l'écran en 0.3 :** un curseur s'arrête à sa borne, mais ne dit pas lui-même pourquoi ; seul le bandeau « Protection des visages » l'explique, pour tous. Un réglage fermé porte un bouclier et sa raison ; une courbe adoucie et la correction des lignes qui penchent ont leur phrase. Remettre la protection prévient que des réglages ont été ramenés, sans dire lesquels. Coller des réglages les nomme ; coller sur plusieurs photos dit combien ont été limitées.

## Hautes lumières et ombres
En 1.0, ces réglages sont des courbes ponctuelles (classe A). Une version locale adaptative serait de classe B et relèverait d'une ADR.

## Cas du RAW
La référence B d'un RAW est son développement classique avec la recette courante : aucun « original » affichable n'existe avant ce développement. Un débruitage RAW appris est de classe C ou D et reste donc interdit en zone protégée.

## Précisions des modes PRO et DOCUMENTAIRE, appliquées depuis la 0.4 ◆
En PRO, les réglages uniformes de classe A gardent les domaines complets du doc 04 : ils s'appliquent aussi à la référence B. Une zone locale posée sur une zone protégée ne dépasse jamais ce que le Documentaire permet à la photo entière.

| Réglage d'une zone, en PRO, sur une zone protégée | Borne |
|---|---|
| Exposition | ± 0,5 EV |
| Contraste | ± 15 |
| Hautes lumières, ombres | ± 30 |
| Balance des blancs, teinte | ± 10 |
| Saturation | ± 10 |

Des zones superposées partagent la borne d'une seule : au même endroit, leur total n'est jamais plus fort.

Le contrôle final compare ensuite les pixels protégés à la même photo sans zone, ni netteté, ni défloutage. Au-delà d'un de ces seuils ◆, le résultat attend l'avis de l'utilisateur : écart de couleur moyen de 4 (distance OKLab × 100, sur les carrés de 8 × 8 pixels qui changent visiblement), écart de couleur de 8 sur un seul carré, détails fins hors de 0,80 à 1,25 fois ceux de la photo. Les mesures sont dans l'[ADR-17](../ADR/ADR-17-modes-0.4.md).

| Réglage, en DOCUMENTAIRE | Borne |
|---|---|
| Balance des blancs d'une photo déjà développée | − 18 à + 23 sur l'échelle du curseur, soit ± 800 K autour de la lumière du jour |
| Teinte (vert – magenta) | ± 16 |
| Courbes | écart de 0,075 au plus avec la droite |
| Exposition et exposition automatique | se partagent 1 EV |

En Documentaire, un réglage permis mais trop fort est ramené à sa borne et annoncé. Une opération interdite est refusée, et rien n'est enregistré.

## Où sont les pixels protégés
| Ce que l'on sait de la photo | Zone protégée |
|---|---|
| l'utilisateur a confirmé qu'il n'y a personne | aucune ; Strict et Pro ouvrent les domaines complets |
| masque des personnes présent, intact, et couverture `CONFIRMED` ou `RELIABLE` | le masque ; ailleurs, la colonne « hors zone » |
| tout autre cas | toute la photo |

Avec un masque, le moteur suit deux recettes : celle demandée autour des personnes, et la même, ramenée aux bornes de la zone protégée, sur elles. Le masque servi déborde de 6 pixels de photo ◆ : ce que l'agrandissement ou la rotation mélange au bord d'une personne reste protégé. Le Documentaire s'applique partout, même sans personne.

## Décision du backend
| Décision | Quand |
|---|---|
| `allow` | la recette s'applique telle quelle |
| `use_conservative` | un réglage est ramené à sa borne, ou les personnes reçoivent moins que le reste |
| `require_review` | le résultat attend l'avis de l'utilisateur (doc 05) |
| `deny` | opération interdite en Documentaire, résultat rejeté ou mode indisponible |

Chaque décision porte ses raisons. RESTAURATION est refusée tant qu'aucune IA de restauration n'est installée. Un résultat fait dans un mode moins protecteur que le mode actuel de la photo ne sort pas.

## Tests
Un test par cellule de la matrice : l'opération permise s'exécute, l'opération interdite est refusée **par le backend**, même si la demande est forgée. Un test par borne : valeur limite acceptée, valeur au-delà refusée ou ramenée. En place pour STRICT, PRO et DOCUMENTAIRE : `crates/core/src/policy.rs` et `crates/core/tests/modes.rs`.
