# ADR-24 — Version 0.9 : variantes, légendes et impression
**Statut :** DÉCIDÉE · 26-12-2026

## Contexte
Plusieurs fonctions du périmètre manquaient encore après la 0.7 : garder deux retouches d'une même photo, choisir ce que l'on copie, lire les légendes, préparer une impression. Elles rejoignent la version candidate au lieu d'attendre.

## Décisions

### 1. Une variante est une recette, pas une copie
Le fichier d'origine reste seul. Une variante garde sa suite d'étapes ; une seule est ouverte à la fois, et c'est elle que prennent l'export, les lots et la bibliothèque. Une photo sans variante ne crée aucune ligne de plus au catalogue.

### 2. Une variante ne contourne pas la protection
Chaque variante a son mode. Rouvrir une variante moins protégée que celle que l'on quitte demande le même accord dans une boîte de Windows. Ses réglages repassent par les limites du jour.

### 3. On choisit ce que l'on colle
Lumière, couleur, courbes, détails, effets, cadre, zones, réparations : par groupes. Un groupe se colle en entier.

### 4. Une légende se relit, elle ne se recopie pas
L'export écrit un XMP neuf, limité au titre, à la description, aux auteurs, aux droits et aux mots-clés, selon le choix de confidentialité. Le bloc d'origine n'est jamais recopié : il peut contenir une position ou un historique.

Les étoiles données dans la bibliothèque partent avec elle, dans le champ `xmp:Rating` que lisent les autres logiciels de photo. « Tout retirer » les enlève aussi. Le fichier d'origine n'est jamais complété.

### 5. L'épreuve est une estimation, et l'écran le dit
Un profil ICC importé sert à voir les couleurs qui seront perdues. Il ne sert pas à écrire le fichier : l'imprimeur fait la conversion. Un profil est ouvert dans le moteur isolé, jamais dans l'application.

### 6. Une photo d'imprimerie a besoin de son profil
Une image à quatre encres sans profil n'a pas de couleur certaine. Elle est refusée avec sa raison, au lieu d'être montrée avec de fausses couleurs.

### 7. Le moiré se retire dans la couleur seulement
La clarté ne bouge pas. Le réglage est à zéro au départ, et fermé si une personne est protégée.

## Limites
- Aucun fichier ni profil venu d'un imprimeur n'a été essayé.
- Deux variantes ne se comparent pas côte à côte.

## Retour arrière
La migration ajoute une table et un nom d'étape. Sans elles, la variante ouverte reste la recette de la photo ; les autres restent dans l'historique.
