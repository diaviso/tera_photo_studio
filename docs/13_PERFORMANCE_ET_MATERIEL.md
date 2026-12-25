# 13 — Performance, ressources et matériel

## Profils de machine (cibles de qualification, non prérequis certifiés)
| Profil | Configuration indicative | Stratégie |
|---|---|---|
| Essentiel | Windows 11 x64, 8 Go RAM, iGPU, CPU moderne, SSD | classique + preview réduit, CPU ONNX léger si qualifié |
| Créateur | 16 Go RAM, GPU 4–8 Go VRAM, SSD | 1 inference GPU, tuiles adaptatives |
| Studio | 32 Go+ RAM, GPU 8–16 Go+ | SR plus ambitieux, lots, previews riches |
| Expert | mémoire/GPU haut niveau | modèles lourds uniquement si pack et benchmark compatibles |

Windows 11 24H2+ requis pour EP WinML dynamiques si utilisés ; détecter version/driver/device. Voies retenues : processeur et Windows ML ; CUDA en plan B ([ADR-05](../ADR/ADR-05-gpu.md)). Le premier téléchargement d'un moteur GPU par Windows demande le réseau et un consentement ; ensuite, usage hors connexion. Un seul runtime par process ; CPU fallback réel. Ne pas annoncer NPU universel, plusieurs GPU, ARM ou Windows 10 sans tests. Auto-device détecte capacités et fait self-test ; préférence manuelle réversible ; afficher moteur réellement exécuté.

## Calcul mémoire
Image RGB float32 7680×4320×3×4 = 398 131 200 octets (~380 MiB) pour un seul buffer. Plusieurs buffers + activations de modèle + cache = bien davantage. 16K UHD 15360×8640 ~1.48 GiB par buffer ; une photo 3:2 en 15360×10240 ~1.76 GiB. Calculer avec checked arithmetic et formats réels. Budget = min(configuredMax, available*facteur prudent) moins réserve UI/système/moteur. Ne pas réserver intégralité RAM/VRAM annoncée. Sur CPU-only : offrir changement dimension/runtime, pas de fallback payant automatique. Taille fichiers RAW/intermédiaires et output inconnue estimée en fourchette ; staging par job et réserve espace avant lancement ; libérer références expirées.

## Tiling
Pour modèle supporté : input tiles (taille initiale issue manifest qualifié), halo/overlap selon receptive field et padding, scale exact ; stitch avec crop halo et pondération fenêtre (sans seams), positions entières et alignées. Tester bord et images non multiples. Ne pas tuiler un modèle non compatible si résultat incohérent. Tile size adaptatif OOM : libérer sessions/intermédiaires → réduire tuile ×0.5 jusqu'au min qualifié → autre moteur local choisi si consentement à substitution ; sinon erreur. Aucun GPU OOM ne peut contourner IdentityLock. Grands formats traités par bandes dans `image_core`, ne pas alloc toute image à chaque étape. Pour compositing protecteur, masks et baseline tuilables alignés sur même T, feather hors inner, vérifier seams et bords. Ne pas stocker 500 images décodées simultanément.

## Budgets UX (cibles à mesurer sur profil Créateur)
- UI interactive : frame 16.7 ms cible en interactions Canvas ; pendant jobs garder input réactif, aucun traitement pixel lourd thread UI.
- Lancer fenêtre <3 s cold target hors runtime IA ; import scroll première grille <3 s pour 100 miniatures progressives, sans attendre totalité.
- Changement route <200 ms cible hors chargement données ; sliders preview <150 ms (p95, transport vers la fenêtre compris) à 1600×1067, rendu complet async clairement indiqué. Mesure du 24-12-2026 dans l'application d'essai installée : 28 à 30 ms p95 par mémoire partagée, contre 143 à 155 ms par messages ([ADR-01](../ADR/ADR-01-stack.md)). Mesure du 25-12-2026 dans la 0.3, vrais réglages, photo de 24 mégapixels, image allégée du geste : 57 à 106 ms p95 selon le curseur, 158 ms au pire ([ADR-16](../ADR/ADR-16-retouche-0.3.md)). À refaire sur une machine plus modeste ; le rendu complet qui suit n'est pas encore indiqué à l'écran.
- Annulation locale : prise en compte UI immédiate et stop à prochaine frontière de tuile ; kill process si délai qualifié dépassé.
- Catalogue 10k assets : pagination/virtualisation, recherche locale <300 ms cible avec indexes sur dataset synthétique ; pas de base64.
- Jobs : vitesse par mégapixel mesurée, pas de SLA 4K/8K universel, ETA confidence ; p50/p95 temps, peak RAM/VRAM et espace ; qualifier 1, 100, 500 photos, formats et GPU.

## Mesure et monitoring
Instrumentation locale opt-in/export : phase decode, analysis, preview, model, composition, encode, guard ; CPU wall, GPU timing si API fiable, peak private bytes/VRAM si accessible sinon unknown ; cache hits, queue wait, retries, error reasons. Benchmark standard : corpus fixture stable, hardware/driver/runtimes, résolution et model pins, warm/cold 3+ runs si faisable, p50/p95, hash/intermédiaires, quality verdict. Ne pas inventer temps ni résultats. Profil batterie limite threads et cap GPU ; suspend/resume respect Windows, état durable. Cache LRU avec limite configurable, active leases exclues. Large source/destination sur volume externe vérifier espace et disponibilité. Consommation réseau affichée pour téléchargement/cloud, limiter concurrence et timeout.

## Gates
Test CPU-only + GPU NVIDIA et Intel par Windows ML (tous deux présents sur la machine de référence, doc 15) ; AMD annoncé seulement après test sur machine AMD. Test 500 photos : aucune croissance mémoire monotone anormale, aucune source modifiée, progression honnête, reprise kill ; si échec, réduire limites et annoncer support réel. 8K et 16K test dimension et export cohérent sur matériel qualifié, pas simple preview. Qualité avant vitesse.
