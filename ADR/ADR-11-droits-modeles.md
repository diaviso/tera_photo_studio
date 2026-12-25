# ADR-11 — Droits des modèles IA
**Statut :** DÉCIDÉE · À PROUVER en P0 — 24-12-2026

## Contexte
La licence du code d'un modèle ne règle pas les droits sur ses poids ni sur les images d'entraînement. Constats du 24-12-2026 :
- Real-ESRGAN : code BSD-3 ; entraîné notamment sur DIV2K, dont la page limite l'usage à la recherche académique. La question publique sur l'usage commercial des poids est ouverte, sans réponse.
- SwinIR et HAT : code Apache-2.0. NAFNet : code MIT. Droits des poids non établis.
- CodeFormer : usage non commercial.
- YuNet (détection de visages) : fichiers publiés sous licence MIT. Données d'entraînement à examiner.
- SAM 2 : code et poids annoncés Apache-2.0.
- Segmentation des cheveux et de la tête : aucun candidat dans le kit v1.0. Modèles MediaPipe à étudier, licence des poids non vérifiée.

## Décision
**Demande du titulaire (24-12-2026) :** l'IA repose sur des modèles **gratuits**, installés directement dans l'application et exécutés sur l'ordinateur, sur le principe de VoiceStudio ou d'Ollama. Ni abonnement, ni service en ligne.

### Trois façons d'ajouter un modèle
| Geste | Modèles concernés |
|---|---|
| **Déjà inclus** dans l'installateur | modèles de protection (visages, personnes, cheveux) : le mode Strict en dépend, ils sont légers et sous licence permissive |
| **Installer** en un clic depuis le catalogue | modèles d'amélioration ; téléchargement depuis la source officielle, taille et licence affichées, empreinte vérifiée |
| **Importer un fichier** | tout modèle ONNX que l'utilisateur possède ; contrôlé et testé avant usage, classé D par défaut |

### « Gratuit » ne veut pas dire « tout usage permis »
Chaque modèle porte une étiquette visible :
- **Libre, usage commercial permis** : proposé par défaut.
- **Non commercial seulement** : absent du catalogue ; import possible sous la responsabilité de l'utilisateur, avec avertissement.
- **Droits incertains** : absent du catalogue jusqu'à clarification.

VoiceStudio donne le même avertissement : ses modèles par défaut sont gratuits mais non commerciaux.

### Trouver le modèle d'agrandissement
Hypothèse prudente : **le logiciel sera diffusé commercialement.** Dans l'ordre :
1. un modèle gratuit dont la licence couvre clairement les poids, ou un accord écrit des auteurs ;
2. sinon un **modèle maison** gratuit, fidèle (classe C, doc 19), entraîné sur des images du domaine public. Le jeu PD12M, publié sous licence CDLA-Permissive-2.0, est la première piste.

### Et Ollama ?
Ses modèles servent surtout au texte ; aucun modèle d'agrandissement de photos n'y a été trouvé. Ollama pourra servir plus tard d'assistant facultatif (« rends cette série plus chaude »), qui propose des réglages sans toucher aux images (doc 09).

## Résultat de E7 (24-12-2026)
| Besoin | Modèle retenu ou piste | Licence déclarée | Conclusion |
|---|---|---|---|
| Visages | YuNet, OpenCV Zoo | MIT | retenu |
| Personnes | YOLOX, OpenCV Zoo | Apache-2.0 | retenu |
| Cheveux, peau | MediaPipe multiclasse 256×256, converti en ONNX | Apache-2.0 selon la conversion | retenu pour les essais ; fiche officielle de Google à lire avant livraison |
| Défloutage | NAFNet, OpenCV Zoo | MIT | candidat sérieux |
| Remplissage | LaMa, OpenCV Zoo | Apache-2.0 | candidat sérieux |
| Agrandissement | Real-ESRGAN, SwinIR | BSD-3, Apache-2.0 pour le code | **non réglé** : entraînés sur des images réservées à la recherche. Demande aux auteurs ou modèle maison |

**Mise à jour du 25-12-2026.** Visages : BlazeFace grand champ (Apache-2.0) remplace YuNet, voir l'ADR-12. Cheveux et peau : la fiche de Google confirme Apache-2.0 ; les deux modèles sont convertis ici, depuis les fichiers d'origine, par une méthode que chacun peut refaire (`tools/models/LISEZMOI.md`). Agrandissement : PULSE (MIT, poids compris) est la première piste pour la 0.5.

La licence déclarée d'un modèle ne dit rien de ses images d'entraînement. Ce point reste à examiner pour chaque ligne avant la 1.0.

## Conséquences
L'absence de modèle ne bloque pas les versions 0.1 à 0.4. Elle bloque la 1.0.

## Preuve encore attendue
Choix du modèle d'agrandissement, et fiche de droits complète par modèle (registre du doc 18). Cette analyse technique ne remplace pas un avis juridique.

## Retour arrière
Un modèle dont les droits deviennent douteux est retiré du catalogue signé ; les résultats déjà produits restent utilisables.
