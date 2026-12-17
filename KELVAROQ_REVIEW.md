# Revue ciblée Kelvaroq pour RAZKA

Source examinée : https://github.com/fablinoo/kelvaroq, commit `233b89f` (clone superficiel, branche `main`). Licence déclarée GPL-3.0-or-later ; les composants tiers ont leurs propres licences. Le clone est temporaire et n'est pas inclus dans RAZKA. Aucun binaire, profil PGO ni shader de remplacement du dépôt externe n'a été importé.

## Sélection

| Sujet | Constat vérifié | Décision |
|---|---|---|
| Compilation Windows | `engine/Cargo.toml` utilise fat LTO et une unité de codegen ; RAZKA le fait déjà dans `scripts/build-release.ps1` pour le runtime de release, avec `x86-64-v3`. | Déjà présent pour les releases ; ne pas ajouter un second profil redondant ni prétendre à un gain. |
| PGO | `engine/pgo/build.sh` consomme un profil préparé pour le binaire et le code Kelvaroq, compilé avec la toolchain indiquée par le projet. | Ne pas importer son `.profdata` : il ne représente pas RAZKA. Envisager un profil propre, après instrumentation reproductible et comparaison de performances sur RAZKA. |
| Garde-fou indirect | Le README et `engine/crates/kelvaroq-gpu/src/submission/indirect/guard.rs` indiquent que son guard est désormais opt-in ; le projet rapporte un coût possible en FPS sur AMD. | RAZKA a ses propres guards RT et mesh distincts (`crates/larp-gpu/src/indirect.rs`, `draw.rs`), déjà opt-in. Ne pas assimiler les deux implémentations ni retirer des barrières ; mesurer coût et stabilité sur Radeon avant toute modification de défaut. |
| Optimisations du titre | `engine/crates/kelvaroq-game/src/free_list.rs` contient des adresses spécifiques à une empreinte d'exécutable. | Non repris : dépend du binaire exact et de son intégration, nécessite audit de sûreté, provenance et tests réels. |
| Mesures | `benchmarks/` regroupe des relevés de matériel et réglages différents, et non des comparaisons contrôlées RAZKA avant/après. | Ne pas présenter ces chiffres comme des gains RAZKA. Utiliser une scène, un pilote et des réglages identiques pour une comparaison reproductible. |
| Linux | Kelvaroq décrit une cible D3D12 Windows ; RAZKA possède déjà un wrapper Linux/Proton. | Préserver `linux/` ; ne pas remplacer le wrapper ni importer ses binaires. |

## Corrections effectuées dans cette branche

Le contrôle Windows de la PR #30 échouait sur `cargo fmt` avant compilation. Les deux fichiers Rust modifiés par les travaux précédents ont été remis en forme avec le port WASM de rustfmt (`@scalar/rust-fmt` 0.5.0, édition 2024, largeur 100). Cela ne remplace pas la vérification de la toolchain exacte en CI. Aucune optimisation externe n'a été intégrée ; le guard mesh demeure expérimental et non validé sur GPU.
