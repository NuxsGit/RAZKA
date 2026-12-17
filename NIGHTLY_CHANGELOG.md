# Audit de la feuille de route RDNA — état initial

Audit **préliminaire**, non exhaustif, du checkout `arena/323a591e-razka` (décembre 2026). La cible prioritaire est Windows natif (D3D12, Adrenalin, amdxc64) ; la version Linux reste prise en charge sans changement de ses scripts. Les statuts décrivent les preuves trouvées dans le dépôt, pas une validation matérielle. « À faire » signifie non réalisé, et ne doit pas être confondu avec un stub implémenté. Les lignes groupent tous les sous-points de la demande ; elles demandent une revue détaillée avant implémentation.

## Architecture et limites

- Workspace Rust : `crates/`, `apps/`, `Cargo.toml` ; launcher TypeScript/Tauri : `launcher/` ; scripts : `linux/`, `scripts/` ; shaders : `shaders/`. La traduction du runtime est **D3D12.X vers D3D12 hôte** (`crates/larp-gpu`), et les shaders sont traduits par `crates/larp-shader`.
- Linux est expérimental : `linux/README.md`, `linux/run.sh` lancent le runtime **Windows** sous Wine/Proton, avec D3D12→Vulkan fourni par **vkd3d-proton**, externe au dépôt. Ce n'est pas un backend Vulkan natif. Les extensions Vulkan ne peuvent donc pas être simplement activées dans RAZKA : leur sélection et de nombreux détails matériels appartiennent à vkd3d-proton et au pilote.
- La présence d'un chemin FSR ne prouve ni FSR 4.1 actif, ni MFG, ni AFMF 2.1 : le runtime externe, le pilote et le résultat réel doivent être vérifiés. Le launcher indique notamment une génération FSR 2× ; les réglages de pilote ne sont pas des fonctionnalités implémentées par le runtime. Pas de preuve trouvée d'un composant nommé DrawBoost ; ne pas supposer que le tri de draws est sûr ou existe sous ce nom.
- Branche fixée par l'environnement : aucune création de branche. Les fichiers de workflows modifiés avant cet audit ne sont pas inclus dans ses changements.

## Checklist phases 1–7

Statut initial : `[DÉJÀ PRÉSENT]` = comportement précis identifié dans le code ; `[PARTIEL]` = seulement une partie ou un mécanisme voisin ; `[MANQUANT]` = demandé non identifié dans le dépôt, ce qui n'exclut pas un mécanisme externe du pilote. Statut final : hors les ajouts expérimentaux non compilés des points 3 et 4, les points partiels/manquants restent **À FAIRE**. L'état final ne prétend donc pas être un des statuts de complétion demandés.

| # | Point | Initial | Final | Éléments / limites |
|---|---|---|---|---|
| 1 | Handle de size query limité aux buffers | DÉJÀ PRÉSENT | DÉJÀ PRÉSENT | `crates/larp-shader/src/emit/lower.rs`, `size_view_handle` ; validation GPU à faire |
| 2 | PLAIN_INTS et inversion AST | PARTIEL | À FAIRE | `crates/larp-shader/src/emit/lower.rs`, `emit/mod.rs` ; couverture complète des réécritures à vérifier |
| 3 | Switches AMD, wave, heap, workers, glass | PARTIEL | PARTIEL — NON COMPILÉ | `emit/mod.rs`, `descriptor/host.rs`, `pipeline/make.rs` : cap de 8 workers AMD étendu aux overrides explicites sous flag opt-in, tests Rust ajoutés mais non exécutés ; wave tuning non vérifié ; glass dépend de l’appareil |
| 4 | Guards GPU RT et mesh | PARTIEL | PARTIEL — NON COMPILÉ | `crates/larp-gpu/src/indirect.rs`, `draw.rs` : guard RT existant ; guard mesh expérimental opt-in, non validé |
| 5 | Ring upload persistant ReBAR | PARTIEL | À FAIRE | `crates/larp-gpu/src/hostmem.rs`, `heaps.rs` ; contrat ring/ReBAR demandé non établi |
| 6 | Hiérarchie descriptor heap/buffer/sets Vulkan | MANQUANT | À FAIRE | Backend Vulkan externe ; `crates/larp-gpu/src/descriptor/` utilise D3D12 |
| 7 | Root signatures <13 DWORD et push constants | PARTIEL | À FAIRE | `crates/larp-gpu/src/pipeline/host.rs` ; limite et mapping Vulkan non établis |
| 8 | Samplers immuables et copies batchées | PARTIEL | À FAIRE | `crates/larp-gpu/src/tablefill.rs`, `descriptor/host.rs`, `pipeline/host.rs` ; batching demandé à vérifier |
| 9 | Tri secondaire de draws | MANQUANT | À FAIRE | Aucun DrawBoost identifié ; réordonner des draws peut changer la sortie |
| 10 | Present sans round-trip | PARTIEL | À FAIRE | `crates/larp-gpu/src/frame.rs`, `host.rs` ; comportement Wayland/DXGI à mesurer |
| 11 | ClearUAV natif | PARTIEL | À FAIRE | `crates/larp-gpu/src/passes.rs`, `host.rs` ; chemin Vulkan dépend de vkd3d-proton |
| 12 | Fusion des barrières | PARTIEL | À FAIRE | `crates/larp-gpu/src/list.rs` ; cas exact non établi |
| 13 | VK_EXT_host_image_copy | MANQUANT | À FAIRE | Backend Vulkan externe |
| 14 | Async compute forcé | PARTIEL | À FAIRE | `crates/larp-gpu/src/queues.rs`, `apps/larp/src/subrender.rs` ; overlap strict non établi |
| 15 | Mesh + Hi-Z et conversion VS/GS | PARTIEL | À FAIRE | Traduction mesh existante dans `crates/larp-shader` ; conversion et Hi-Z demandés non établis |
| 16 | VK_AMDX_shader_enqueue | MANQUANT | À FAIRE | Backend Vulkan externe |
| 17 | Vulkan graphics pipeline library | PARTIEL | À FAIRE | `crates/larp-gpu/src/pipeline/` : cache/pipelines D3D12 ; GPL Vulkan non établi |
| 18 | Alignement pipeline RADV | MANQUANT | À FAIRE | Réorganisation matérielle non établie ; driver externe |
| 19 | Batch des builds RTAS | PARTIEL | À FAIRE | `crates/larp-gpu/src/rt.rs` ; synchronisation exacte à examiner |
| 20 | Opacity micromap | MANQUANT | À FAIRE | Backend Vulkan externe ; nécessite données et support réels |
| 21 | BVH8, packets, OBB | MANQUANT | À FAIRE | Implémentation BVH hôte appartient au pilote ; aucune activation démontrée |
| 22 | Refit asynchrone et merge sort | PARTIEL | À FAIRE | `crates/larp-gpu/src/rt.rs` ; stratégie demandée non établie |
| 23 | RayFlags, tMin et lecture hit | PARTIEL | À FAIRE | `crates/larp-gpu/src/rt.rs`, `crates/larp-shader/` ; forcer des flags génériques peut changer le rendu |
| 24 | DirectStorage / io_uring | MANQUANT | À FAIRE | Aucun chemin io_uring identifié ; NVMe→VRAM direct n'est pas garanti par ReBAR |
| 25 | Sparse residency | PARTIEL | À FAIRE | `crates/larp-gpu/src/sparse.rs` ; virtual texturing basé visibilité non établi |
| 26 | Pool transient avec aliasing | PARTIEL | À FAIRE | `crates/larp-gpu/src/heaps.rs` ; pool et analyse de durée de vie non établis |
| 27 | Préserver DCC | PARTIEL | À FAIRE | `crates/larp-gpu/src/texture.rs` et gestion des ressources ; suppression aveugle de flags invalide des usages légitimes |
| 28 | D24→D32 et reversed-Z | PARTIEL | À FAIRE | Formats gérés dans `crates/larp-gpu/` ; conversion globale et reversed-Z non établis et changent la sémantique |
| 29 | Flux position séparé | MANQUANT | À FAIRE | Nécessite réécriture des données et pipelines du titre |
| 30 | Copies Buffer→Image et primitive restart | PARTIEL | À FAIRE | Copies D3D12 dans `crates/larp-gpu/` ; interdiction globale non établie et potentiellement incorrecte |
| 31 | Remplacer discard par pré-passe | MANQUANT | À FAIRE | Peut changer transparence, profondeur et ordre ; nécessite cas et tests dédiés |
| 32 | Cache shaders versionné/compressé/partage | PARTIEL | À FAIRE | `crates/larp-gpu/src/shader_cache.rs`, `pipeline/blobs.rs` ; métadonnées et partage demandés non démontrés |
| 33 | RGB32 et swizzle 8×8 | MANQUANT | À FAIRE | Transformation globale non établie ; formats et ordre d'accès font partie du contrat shader |
| 34 | LDS AoS→SoA | MANQUANT | À FAIRE | Nécessite analyse par shader, pas une transformation aveugle |
| 35 | VRS dynamique | MANQUANT | À FAIRE | Backend Vulkan externe ; protection UI à concevoir |
| 36 | WMMA / sélection FSR 4.1 | MANQUANT | À FAIRE | Backend FSR externe ; ne pas prétendre contrôler ses modèles/ISA |
| 37 | Transpose WMMA | MANQUANT | À FAIRE | Pas de passe ML dédiée identifiée |
| 38 | Sélection version FG indépendante | MANQUANT | À FAIRE | `LARP_FSR_FG_VERSION` non identifié ; `crates/larp-hle` utilise des runtimes externes |
| 39 | Résolution dynamique Auto-FSR | PARTIEL | À FAIRE | Réglages FSR `crates/larp-hle/src/settings.rs` ; contrôleur demandé non établi |
| 40 | Affinité SMT-aware | MANQUANT | À FAIRE | Placement physique et rôles non démontrés ; sur Wine la topologie et l'affinité requièrent validation |
| 41 | Anti-Lag / present wait / pacing | PARTIEL | À FAIRE | `crates/larp-gpu/src/frame.rs` : frames ahead ; extensions et synchronisation Wayland non établies |
| 42 | GameMode, governor, P-state et restauration | MANQUANT | À FAIRE | Hooks natifs Linux non identifiés ; restauration après SIGKILL ou panne ne peut être garantie par un handler |
| 43 | Overlay et variables de diagnostic demandés | PARTIEL | À FAIRE | `crates/larp-gpu/src/list/thin.rs`, `frame.rs`, `pipeline/host.rs` ; métriques existantes mais pas les variables ni l'overlay complets demandés |
| 44 | Profils console et Zen 5 AVX-512 | PARTIEL | À FAIRE | `apps/larp`, `launcher/src-tauri/src/config.rs` : profils ; `Cargo.toml` : release-native explicite ; autodétection/binaire AVX-512 non établi |
| 45 | Preflight Mesa et extensions | PARTIEL | À FAIRE | `linux/setup.sh`, `launcher/src-tauri/src/pcsetup.rs` : contrôles partiels ; pas d'inventaire complet des extensions demandé |

## État des ajouts et dépendances

### Implémenté et testé

- Ce journal d'audit ; aucun changement au wrapper Linux. Les tests simulés Linux et les tests/build du launcher réussissent, mais ne valident pas les changements GPU.

### Implémenté mais non compilé

- Phase 1, point 3 : `crates/larp-gpu/src/pipeline/make.rs` plafonne à 8 les workers AMD avec `RAZKA_AMD_WORKER_CAP=1`, même lorsqu'un override explicite (`LARP_PIPELINE_WORKERS`, `LARP_PRELOAD_THREADS` ou `LARP_PRELOAD_CPU`) demande davantage, et journalise le plafonnement. Les autres vendeurs et les valeurs jusqu'à 8 restent inchangés. Tests unitaires ajoutés mais **non exécutés** faute de toolchain Rust ; la validation Windows et les mesures de performance restent indispensables. Ce cap limite les workers de la file, pas nécessairement toute compilation simultanée sur les threads du titre. Sans ce flag le comportement existant est préservé.
- Phase 1, point 4 : `LARP_GUARD_MESH_INDIRECT=1` active un clamp GPU expérimental pour `ExecuteIndirect` mesh : les enregistrements actifs sont copiés en scratch, les `x` > 65 535 sont vidés et `y/z` sont plafonnés à 1 (les zéros restent à zéro). La passe préexistante applique aussi un budget global par liste, susceptible de supprimer du travail légitime ; elle ne modifie pas les arguments/count d'origine. En cas d'échec d'allocation/compilation de la passe, le draw concerné est refusé. Tests de layout ajoutés, mais **non compilés et non exécutés** ; aucun test GPU ou preuve d'absence de stall. Sans le flag le chemin préexistant reste inchangé.
- Le reste des phases 1–7 et l'audit intégral restent à faire ; aucun bénéfice en jeu ni correction de crash n'est démontré.

### Dépendances externes

- Linux : Wine/Proton, vkd3d-proton et Mesa RADV ; tests du wrapper à préserver. Le cap commun au runtime D3D12 peut également s'appliquer sous Wine si l'adaptateur est identifié comme AMD.
- Windows : Agility SDK, pilote Adrenalin et compilateur `amdxc64.dll` ; build et validation réels sur RX 9060 XT nécessaires.

### Commits et fichiers

- Phase 0 : `NIGHTLY_CHANGELOG.md` (identifiant via `git log -- NIGHTLY_CHANGELOG.md`).
- Phase 1 : `crates/larp-gpu/src/pipeline/make.rs`, `crates/larp-gpu/src/indirect.rs`, `crates/larp-gpu/src/draw.rs` et ce journal (identifiants via `git log -- <fichier>`).

## Tests effectués

- `npm test` dans `launcher/` : 88/88 réussis ; `npm run build` : TypeScript et Vite réussis.
- `bash linux/tests/launcher.sh` : réussi ; tests de wrappers avec outils simulés, **pas** une compilation ou un rendu réel.
- `cargo test --locked --offline -p larp-shader` et `cargo test --locked --offline -p larp-gpu amd_pipeline_exceptions_are_narrow_and_overridable` et `cargo test --locked --offline -p larp-gpu guarded_mesh_layout_checks_stride_offsets_and_size` : impossibles, `cargo` absent du PATH.
- PR #30, run Windows 49934577663 : échec à `cargo fmt` avant compilation ; correction de mise en forme soumise, nouvelle CI nécessaire.
- `bash linux/build.sh --check-deps` : échec, `rustup` absent. Aucun build runtime Windows/Linux et aucun test GPU réel réalisés pendant cet audit.

## Tests matériels RX 9060 XT à effectuer

- [ ] Identifier version Mesa/RADV, noyau, Proton/vkd3d-proton, configuration Wayland et périphérique Vulkan réel ; comparer Windows natif et conserver les logs complets.
- [ ] Démarrage à froid et cache chaud, shaders/pipelines, puis scène RT prolongée : absence de reset, de monde noir et de corruption ; tester les changements un par un.
- [ ] Confirmer par journaux et images que FSR et frame generation sont réellement actifs, et distinguer les fonctions du runtime des réglages pilote.
- [ ] Mesurer frametimes, 1 % et 0,1 % lows, charge CPU/GPU et pics avant/après sur parcours reproductible ; comparer 30/60 FPS sans promettre de gain.
- [ ] Vérifier les modes Series X/S, resize, sauvegardes et rendu du launcher ; retester après changement de pilote et de caches.
- [ ] Comparer les garde-fous et overrides uniquement dans des runs isolés ; conserver un chemin de retour aux valeurs par défaut.

### Variables existantes à examiner (non exhaustif)

`LARP_THIN_TRACE_MS`, `LARP_PSO_BIND_TRACE_US` : traces de timing ; consulter leurs parseurs pour unités et valeurs. `LARP_GUARD_RT_DISPATCH=1` active le guard RT expérimental ; `LARP_UNCAPPED_VIEWS=1` est un opt-in potentiellement dangereux sur AMD ; `LARP_AMD_GLASS_PREPASS=1` force la pré-passe. `LARP_PLAIN_INTS`, `LARP_BVH_FENCES`, `LARP_HEAP_FIRST_LANE`, `LARP_COHERENT_VIEWS`, `LARP_NO_LIVE_QUADS`, `LARP_KILLS_GO_ON` sont définis dans `crates/larp-shader/src/emit/mod.rs` ; vérifier leurs règles exactes avant expérimentation. `RAZKA_AMD_WORKER_CAP=1` est un flag expérimental non compilé, à ne tester qu’après validation ; `LARP_PIPELINE_WORKERS` et `LARP_IN_WORLD_PIPELINE_WORKERS` influencent la compilation ; noter les valeurs dans les mesures. Ne pas supposer que `FRAMETIMES`, `LARP_PIPELINE_TRACE`, `LARP_PREPARE_ONLY`, `LARP_PREPARE_SAVE` fonctionnent : ils n'ont pas été trouvés. `LARP_GUARD_MESH_INDIRECT=1` désigne le nouveau guard expérimental, non compilé ni validé sur GPU.
