# ADR-02 — Profondeur et espaces couleur
**Statut :** DÉCIDÉE · prouvée le 24-12-2026

## Contexte
Les mêmes réglages doivent donner le même résultat à l'aperçu et à l'export, sans perte sur les sources 16 bits.

## Options
Travail en sRGB 8 bits (rejeté : perte) ; Rec.2020 linéaire ; **sRGB linéaire non borné (valeurs hors 0–1 conservées).**

## Décision
- Calcul en float32, primaires sRGB, linéaire, **sans écrêtage intermédiaire** : les couleurs hors sRGB restent représentables et ne sont écrêtées qu'à la conversion finale.
- Les courbes, HSL et LUT déclarent leur domaine d'entrée ; la conversion aller et retour est explicite.
- Échange entre processus : format interne à tuiles brutes (en-tête fixe, float32 ou uint16), sans codec tiers.
- Conversions ICC par Little CMS 2, uniquement à l'entrée, à la sortie et pour l'épreuvage.
- L'aperçu est converti en sRGB et libellé « aperçu sRGB » tant que la gestion du profil écran n'est pas prouvée dans WebView2.

## Conséquences
Mémoire plus élevée (12 octets par pixel et par tampon) : traitement par bandes obligatoire au-delà d'un seuil mesuré.

## Résultat de E3, partie couleur (24-12-2026)
- TIFF (brut, deflate, LZW) et PNG 16 bits : les 65 536 valeurs relues sans aucun écart, profil ICC identique octet par octet. Relecture confirmée par une bibliothèque Python indépendante.
- ProPhoto 16 bits vers linéaire flottant, puis retour : écart maximal de 1 sur 65 535.
- ProPhoto, Adobe RGB et Display P3 vers sRGB par Little CMS 2 : écart nul à trois décimales avec un calcul matriciel indépendant (ΔE 1976 pour Adobe RGB et P3). Les couleurs hors sRGB sont conservées en flottant.
- Vitesse : environ 0,24 s par mégapixel et par conversion sur un seul fil. Conversion à répartir sur plusieurs fils.
- Reste à faire en P3 : l'épreuvage et le profil de l'écran.

## Retour arrière
Passer à Rec.2020 linéaire en changeant l'espace déclaré ; les recettes portent `workingSpace` et sont migrées.
