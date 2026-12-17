# PR #23 : tri sélectif du fork Skuza

Revue du 17 décembre 2026 : PR #23, tête `6a4f304a73eb96a7ba3504a956ec93f4d6527614`, 161 commits et 561 fichiers selon l'API GitHub ; en conflit avec `main` au moment de l'examen. `FORK_REVIEW.md` est une analyse locale antérieure sur une révision plus ancienne, pas le contenu complet de la PR actuelle. Ne pas fusionner ce lot globalement : il contient notamment d'autres fournisseurs GPU, des changements de rendu/ordonnancement et des workflows qui ne respectent pas tous le périmètre AMD de RAZKA.

## Portage ciblé

- `f5594ff6a8` / contribution @fantastic-candy #3028 : adaptation du filtrage de la sortie shader imbriquée dans la racine de `Prepare Shaders` dans `apps/larp/src/translate.rs` et `translate/prepare.rs`. La branche canonique du cache strictement sous un répertoire d'entrée est exclue du parcours ; une racine explicitement égale au cache reste analysable. Les autres entrées et les répertoires voisins restent visibles. Le test Rust `preparation_excludes_only_nested_shader_cache` couvre cache imbriqué, voisin, racine explicite et absence de filtre. Adaptation limitée : ni le journal de crash, ni les autres changements du commit composite ne sont repris.
- Ce filtrage évite uniquement de parcourir le cache lorsqu'il est effectivement sous l'entrée. Ce n'est pas un index par conteneur et ne supprime pas la lecture des fichiers de jeu inchangés ; aucun gain sur le temps de préparation réel n'a été mesuré. Le manifest PSO et le cache shaders eux-mêmes ne sont pas modifiés.

## Candidats examinés et non importés

- `bf7b00e3fb` : rend optionnelle la pression streaming du fork ; cette infrastructure n'existe pas telle quelle ici. Les chiffres d'A/B upstream ne sont pas des mesures de RAZKA.
- `2525270b26` : protège un CBV associé au split-lighting absent de cette version et change la politique GPU upload. Ne pas remplacer le comportement auto RDNA 4 déjà en place.
- `4d323f030a` : la gestion locale de contention des descripteurs a déjà son propre yield et ses propres seuils ; pas d'équivalence de gain démontrée.
- `19c68e65a6`, `b3fd722152`, `f95c0ab02c`, `b96831ad00`, `294efd7e6f` et les lots Wave 1–3 : modifications composites des dépendances et du modèle de synchronisation GPU. Elles exigent une analyse et une validation par patch, en particulier l'ordre des soumissions et le risque de changement de sémantique. Aucune n'est fusionnée globalement.
- `fca2777121` et `b487da39f1` : changements du traducteur/clé de cache et shaders susceptibles d'invalider les caches chauds ou de modifier le rendu ; pas de portage sans tests de compatibilité et visuels.

## Validation

Après le commit de code : `npm --prefix launcher test` 95/95, build frontend et `bash linux/tests/launcher.sh` réussis. Rust/cargo indisponible localement : les tests Rust et la compilation Windows doivent être validés par la CI, puis le parcours doit être mesuré sur une installation réelle. Aucun gain FPS ni validation GPU n'est revendiqué. Les modifications de workflows locales préexistantes sont conservées et exclues des commits.
