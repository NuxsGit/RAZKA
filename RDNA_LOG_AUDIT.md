# Audit des anomalies signalées — RDNA 4

Audit du code de la branche, à partir des extraits numériques fournis dans la demande : les fichiers de logs, le binaire `bbc_mods.dll`, les 16 fichiers annexes et la machine Windows ne sont pas disponibles ici. Les numéros de lignes ci-dessous se réfèrent à cette révision ; les causes non démontrées restent des hypothèses.

## 1. Arrêt et log tronqué

`apps/larp/src/main.rs:301-306` charge les mods avant `run::run` ; `apps/larp/src/mods.rs:38-58,78-139` utilise `LoadLibraryW` en ordre de noms. Cela permet effectivement à un mod d'exécuter son code avant le chargement ultérieur de DXGI, mais n'établit ni le mécanisme de hook de ce mod ni un conflit avec lui. Le dossier shader-replace est lu séparément (`crates/larp-gpu/src/shader_replace.rs:325-345`).

Des handlers existent déjà : `apps/larp/src/run.rs:250-258`, `crates/larp-loader/src/crash.rs:114-130`, avec rapport d'exception et pile et fichier `crashes.log`. Ils ne sont installés qu'après chargement des mods. `PrepareShaders` installe son filtre final (`apps/larp/src/main.rs:280-289`). Le logger écrit vers stderr (`crates/larp-core/src/logging.rs:69-76`), capturé par le launcher ; celui-ci lit par ligne mais rend aussi le dernier fragment à EOF (`launcher/src-tauri/src/process.rs:497-523`). Il quitte cependant sa boucle au plus une seconde après la fin du processus (`:1018-1024`), ce qui peut laisser des données si les tubes restent ouverts. Une troncature ne prouve ni un crash de mod ni un tampon non vidé. Une terminaison forcée, panne machine ou corruption ne permet pas de garantir un log complet. La capture anticipée d'exception et du dernier shader reste à concevoir/tester sans interférer avec les handlers du jeu et des mods.

## 2. Préparation des shaders

`apps/larp/src/translate/prepare.rs:159-187` parcourt les fichiers séquentiellement, `discovery.rs:61-83` cherche les conteneurs dans chacun, puis seuls traduction et éventuels PSO sont distribués aux workers (`prepare.rs:234-285`). Le cache de traduction ne supprime donc pas le coût de découverte. Aucun index par fichier n'a été ajouté ici : un index correct doit aussi survivre aux suppressions de cache, fichiers partiellement lus, changements de version/mode/remplacements/limites de descripteurs, changements concurrents et crashs pendant son écriture ; il doit reconstituer les octets nécessaires aux modes pipeline et préserver déduplication/ordre. Taille + mtime seules ne sont pas une preuve absolue d'identité. Le temps à chaud de quelques secondes n'est pas atteint ni mesuré.

## 3. Cadence

À cette révision, `settings.rs:528-533` fournit déjà la configuration à `frame::configure_fps`; `crates/larp-gpu/src/frame.rs:155-177` remplace déjà une demande de 16666 ou 16667 µs par la cible configurée, avec plancher propre à la frame generation. La protection live dure quatre frames ; d'autres valeurs (dont 0) ne suivent pas cette branche. Les trois appels signalés ne suffisent donc pas à prouver que la version en cours force 60 Hz. `host.rs:16503-16525` et le Present doivent aussi être considérés : synchronisation écran, travail GPU et limite jeu peuvent produire 60 FPS sans que l'intervalle configuré soit en cause. Le patch logge demande, valeur appliquée, cible et génération en cours ; il ne modifie pas la politique.

## 4. FSR et hitch

Le code actuel limite à une image générée (`framegen.rs:34-35,94-115`), puis tient compte de la capacité offerte (`:169-174`). `settings.rs:160-181,271-279` rabat déjà les anciennes valeurs `4x` sur 2x ; le menu est également borné. `switch` ignore déjà une demande équivalente au générateur et compte actifs (`framegen.rs:1075-1078`). La capacité réelle n'est pas disponible dès lecture initiale de l'INI ; la valeur stockée/affichée et le warning de migration ne sont pas synchronisés ici. Le hitch de 445,8 ms n'est pas attribuable à une recréation sans trace correspondante ; profilage nécessaire.

## 5. Shader replace, compute et verre

`.views` décrit des structures ray-query, pas une conversion générique de listes CBV/SRV (`shader_replace.rs:20-34,339-344,575-588`). `.interface` est aussi reconnu. Le code vérifie les bindings DXIL contre l'interface traduite (`:810-840`). Les quatre sources HLSL présentes indiquent des accès via heap ; les fichiers annexes de la machine ne sont pas présents : impossible de prouver leur contenu, de les convertir ou de les supprimer sans risque.

`apps/larp/src/subrender.rs:38-41,1124-1129` désactive volontairement l'async compute du jeu lorsque des threads de recording sont ajoutés : les deux contextes par thread dépasseraient les 12 slots de suivi. `crates/larp-gpu/src/queues.rs:84-118` pilote séparément la queue compute hôte. Le message distingue désormais ces deux niveaux.

Pour Glass, `pipeline/make.rs:2227-2267` signale des crashs compilateur AMD sur RDNA 4 et ne l'active par défaut que sur IDs RDNA 3 reconnus. Ce sont des observations consignées dans le code, pas une validation locale. Ne pas forcer sur RX 9060 XT sans test. Nouveau compteur `skipped_glass_prepass` au bilan (`:439,1647-1648,1709-1717`) : nombre cumulé de tentatives interceptées, pas nécessairement PSO uniques ni une catégorie exclusive des autres compteurs ; il ne garantit pas une égalité arithmétique.

## 6. Heap, DXGI et contrôles

`descriptor/host.rs:290-315,324-336` partage le million de slots entre le jeu, les slots dynamiques et ceux de staging ; le commentaire relève aussi des risques AMD avec un plus gros heap et des shaders de remplacement à slots fixes. La VRAM ne prouve pas qu'une limite de descripteurs puisse être relevée. Les compteurs `DEVICE_WRITES` (`:339-343`) concernent des écritures CPU et sont sous diagnostics : ils ne prouvent pas qu'un draw a lu un index clampé. Instrumenter une lecture GPU réelle nécessite un shader/compteur et une synchronisation testés ; non ajouté.

`host.rs:16473-16484,16503-16510,17579-17602` tente `SetMaximumFrameLatency` sans flag de swapchain waitable ; l'erreur observée est cohérente avec ce mode, sans être une preuve exclusive. La création/les flags n'ont pas changé ; le fallback fence préexistant est maintenant loggé une seule fois au niveau info, avec code d'erreur. Pas de validation matérielle.

`larp-hle/src/host.rs:19-54,67-80` refuse `rpcrt4.dll` car absent de l'allowlist ; l'impact dépend de l'appelant et du traitement de l'échec, donc inoffensif non démontré. `apps/larp/src/hooks.rs:110-113,172-204` utilise une attente de sécurité de 25 ms et recompte des retours : un seul timeout peut survenir normalement mais sa cause précise n'est pas identifiable avec le résumé. Les réglages heap/object direct et split calls n'ont pas été modifiés.

## Validation et suite

93 tests launcher, build frontend et tests Linux simulés réussis ; `cargo` indisponible localement. Les modifications Rust ne sont donc pas compilées localement. À valider sur Windows natif Adrenalin / RX 9060 XT : runs comparables avec et sans mod, code de sortie et `crashes.log`, timings par étape et traces, scène 3D réelle avec object direct/split calls ; vérifier PSO, manifest, ordre des envois, 60/240 Hz et stabilité FSR. Sans ces résultats, aucune promesse de performance, de correction du crash ou d'absence de régression GPU.
