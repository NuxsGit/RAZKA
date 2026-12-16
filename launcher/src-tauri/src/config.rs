use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::settings::{self, DEFAULT, SETTINGS};

pub const GAME_EXE: &str = "game_scarlett_master.exe";
pub const THEME_TOKENS: &[&str] = &[
    "bg",
    "bg-elevated",
    "surface",
    "surface-hover",
    "border",
    "border-strong",
    "fg",
    "fg-muted",
    "fg-subtle",
    "accent",
    "accent-fg",
    "ok",
    "warn",
    "danger",
];

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Paths {
    pub game_dir: PathBuf,
    pub larp_exe: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub bindings: PathBuf,
    pub shader_replace: PathBuf,
    /// Extra mods folder (`LARP_MODS_DIR`), searched before `mods` beside vodka.exe.
    pub mods_dir: PathBuf,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayStationInput {
    #[default]
    Auto,
    Native,
    Sdl,
}

// Read the old checkbox only when the new selection is absent. A serde
// alias would reject configs containing both keys as a duplicate field.
mod ds_input {
    use super::PlayStationInput;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PlayStationInput, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct SavedInput {
            ds_input: Option<PlayStationInput>,
            #[serde(default)]
            ds_prefer_native: bool,
        }
        let saved = SavedInput::deserialize(deserializer)?;
        Ok(saved.ds_input.unwrap_or(if saved.ds_prefer_native {
            PlayStationInput::Native
        } else {
            PlayStationInput::Auto
        }))
    }

    pub fn serialize<S: Serializer>(mode: &PlayStationInput, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map([("dsInput", mode)])
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LaunchOptions {
    pub console: String,
    pub resolution: String,
    /// FidelityFX provider preference: auto, 3.1 or 4. Passed to the runtime at launch.
    pub fsr_version: String,
    /// Hardware profile override for systems whose PCI IDs are not recognized.
    pub gpu_profile: String,
    pub skip_intro: bool,
    pub stream_budget: Option<u64>,
    pub card_budget: Option<u64>,
    pub kept_mips_mb: Option<u64>,
    pub ultimate_edition: bool,
    pub vice_city_pack: bool,
    pub dlss_preset: String,
    pub dlss_int8: String,
    pub rt: String,
    pub mip_bias: Option<f32>,
    pub subrender_workers: u8,
    pub lazy_pipelines: bool,
    pub prepare_mode: String,
    pub perf_overlay: bool,
    pub hide_pipeline_banner: bool,
    pub auto_minimize: bool,
    pub game_language: String,
    pub ultrawide: bool,
    pub disable_native_mods: bool,
    pub allow_tearing: bool,
    pub vsync: bool,
    pub async_compute: bool,
    pub weather_fix: bool,
    pub gpu_crash_diagnostics: bool,
    #[serde(flatten, with = "ds_input")]
    pub ds_input: PlayStationInput,
    pub ds_triggers: bool,
    pub ds_trigger_strength: String,
    pub ds_lightbar: String,
    pub ds_haptics: bool,
    pub dstorage_cache_gb: Option<u64>,
    pub use_mfg_unlocker: bool,
    pub mfg_unlocker: PathBuf,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            console: "series-s".into(),
            resolution: DEFAULT.into(),
            fsr_version: "auto".into(),
            gpu_profile: "auto".into(),
            skip_intro: true,
            stream_budget: None,
            card_budget: None,
            kept_mips_mb: None,
            ultimate_edition: false,
            vice_city_pack: false,
            dlss_preset: DEFAULT.into(),
            dlss_int8: "off".into(),
            rt: "hardware".into(),
            mip_bias: None,
            subrender_workers: 8,
            lazy_pipelines: false,
            prepare_mode: "full".into(),
            perf_overlay: false,
            hide_pipeline_banner: false,
            auto_minimize: true,
            game_language: "auto".into(),
            ultrawide: false,
            disable_native_mods: false,
            allow_tearing: true,
            vsync: false,
            async_compute: true,
            weather_fix: false,
            gpu_crash_diagnostics: false,
            ds_input: PlayStationInput::Auto,
            ds_triggers: true,
            ds_trigger_strength: "strong".into(),
            ds_lightbar: "dynamic".into(),
            ds_haptics: true,
            dstorage_cache_gb: None,
            use_mfg_unlocker: true,
            mfg_unlocker: PathBuf::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Theme {
    pub preset: String,
    pub colors: settings::Values,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            preset: "radeon".into(),
            colors: Default::default(),
        }
    }
}

/// Use the Windows display language, which may differ from the regional format.
pub fn system_language() -> Option<String> {
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
        let mut name = [0u16; 85];
        // SAFETY: the default sort ID is zero. The binding supplies the buffer length.
        let n = unsafe { LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), Some(&mut name), 0) };
        if n > 1 {
            return String::from_utf16(&name[..n as usize - 1]).ok();
        }
    }
    None
}

fn default_language() -> String {
    "auto".into()
}

pub const SUPPORTED_LANGUAGES: &[&str] = &[
    "auto", "ar", "en", "zh-CN", "zh-TW", "es", "pt-BR", "fr", "de", "ru", "it", "pl", "tr", "ko",
];

pub const SUPPORTED_GAME_LANGUAGES: &[&str] = &[
    "auto", "en-US", "fr-FR", "de-DE", "it-IT", "es-ES", "es-MX", "pt-BR", "pt-PT", "ru-RU",
    "pl-PL", "ko-KR", "zh-CN", "zh-TW",
];

/// Destination paths chosen by legacy migration. `None` keeps the active
/// RAZKA path instead of inheriting a path into the old installation.
#[derive(Clone, Debug, Default)]
pub struct ImportedPaths {
    pub data_dir: Option<PathBuf>,
    pub cache_dir: Option<PathBuf>,
    pub bindings: Option<PathBuf>,
    pub mods_dir: Option<PathBuf>,
    pub install_dir: Option<PathBuf>,
}

/// Adrenalin checklist values. These are user notes for the driver UI, never
/// presented as settings RAZKA has written to the AMD driver.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct RadeonGuide {
    pub anti_lag2: bool,
    pub chill: bool,
    pub chill_min: u32,
    pub chill_max: u32,
    pub boost: bool,
}

impl Default for RadeonGuide {
    fn default() -> Self {
        Self {
            anti_lag2: true,
            chill: false,
            chill_min: 60,
            chill_max: 120,
            boost: false,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Config {
    pub paths: Paths,
    pub launch: LaunchOptions,
    pub radeon: RadeonGuide,
    pub theme: Theme,
    #[serde(default = "default_language")]
    pub language: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            paths: Paths::default(),
            launch: LaunchOptions::default(),
            radeon: RadeonGuide::default(),
            theme: Theme::default(),
            language: default_language(),
        }
    }
}

impl Config {
    pub fn initial(base: &Path) -> Self {
        let from_env = |key| {
            env::var_os(key)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let cwd = env::current_dir().ok();
        let launcher = env::current_exe().ok();
        let beside = launcher.as_deref().and_then(Path::parent);
        let game_dir = from_env("LARP_GAME_DIR")
            .or_else(|| {
                [cwd.as_deref(), beside, beside.and_then(Path::parent)]
                    .into_iter()
                    .flatten()
                    .find(|dir| dir.join(GAME_EXE).is_file())
                    .map(Path::to_owned)
            })
            .unwrap_or_default();
        let larp_exe = [beside, cwd.as_deref(), Some(game_dir.as_path())]
            .into_iter()
            .flatten()
            .filter(|dir| !dir.as_os_str().is_empty())
            .flat_map(|dir| {
                [
                    dir.join("vodka.exe"),
                    dir.join("bin").join("vodka.exe"),
                    dir.join("larp.exe"),
                    dir.join("bin").join("larp.exe"),
                ]
            })
            .find(|file| file.is_file())
            .unwrap_or_default();
        let bindings = from_env("LARP_MNK_BINDINGS").unwrap_or_else(|| {
            let file = game_dir.join("bindings.ini");
            if file.is_absolute() && file.is_file() {
                file
            } else {
                PathBuf::new()
            }
        });
        let data_dir = from_env("LARP_DATA_DIR")
            .or_else(|| existing_subdir(&game_dir, "data"))
            .or_else(|| beside.and_then(|dir| existing_subdir(dir, "data")))
            .unwrap_or_else(|| base.join("data"));
        // A portable install keeps its cache beside the launcher (#709).
        let cache_dir = from_env("LARP_CACHE_DIR")
            .or_else(|| beside.and_then(|dir| existing_subdir(dir, "cache")))
            .unwrap_or_else(|| base.join("cache"));
        Self {
            paths: Paths {
                game_dir,
                larp_exe,
                data_dir,
                bindings,
                cache_dir,
                shader_replace: from_env("LARP_SHADER_REPLACE").unwrap_or_default(),
                mods_dir: PathBuf::new(),
            },
            ..Self::default()
        }
    }

    pub fn load(base: &Path) -> Result<Self> {
        let path = base.join("launcher-config.json");
        match fs::read(&path) {
            Ok(bytes) => {
                // serde_json rejects a UTF-8 byte order mark, which Windows editors add.
                let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
                let mut config: Self = serde_json::from_slice(json)
                    .with_context(|| format!("Reading {}", path.display()))?;
                let beside = env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(Path::to_owned));
                let mut dirty = migrate_core_exe(&mut config.paths, beside.as_deref());
                let clamped = config.launch.subrender_workers.clamp(5, 8);
                if clamped != config.launch.subrender_workers {
                    config.launch.subrender_workers = clamped;
                    dirty = true;
                }
                if config.launch.rt != "hardware" {
                    config.launch.rt = "hardware".into();
                    dirty = true;
                }
                if !SUPPORTED_LANGUAGES.contains(&config.language.as_str()) {
                    config.language = default_language();
                    dirty = true;
                }
                if !SUPPORTED_GAME_LANGUAGES.contains(&config.launch.game_language.as_str()) {
                    config.launch.game_language = "auto".into();
                    dirty = true;
                }
                if dirty {
                    let _ = config.save(base);
                }
                Ok(config)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::initial(base)),
            Err(error) => Err(error).with_context(|| format!("Opening {}", path.display())),
        }
    }

    pub fn export_bytes(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let mut bytes = serde_json::to_vec_pretty(self)?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    pub fn save(&self, base: &Path) -> Result<()> {
        settings::atomic_write(&base.join("launcher-config.json"), &self.export_bytes()?)
    }

    /// Build an active RAZKA configuration from legacy launcher preferences.
    /// User preferences survive, but paths are rebound to the migration
    /// destinations and NVIDIA-only launch options are disabled on Radeon.
    pub fn for_legacy_import(
        &self,
        bytes: &[u8],
        dest: &ImportedPaths,
        amd: bool,
        adjustments: &mut Vec<String>,
    ) -> Result<Self> {
        let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let value: serde_json::Value =
            serde_json::from_slice(json).context("Reading legacy launcher preferences")?;
        let has_preferences = value
            .as_object()
            .is_some_and(|root| ["paths", "launch", "theme", "language"].iter().any(|key| root.contains_key(*key)));
        // Some early launcher-settings.json files contained only a Paths
        // object. Importing those as Config would silently reset preferences.
        let mut next: Self = if has_preferences {
            serde_json::from_value(value).context("Reading legacy launcher preferences")?
        } else {
            self.clone()
        };
        let current = &self.paths;
        let imported = next.paths.clone();
        next.paths.game_dir = if !current.game_dir.as_os_str().is_empty() || !imported.game_dir.is_absolute() {
            current.game_dir.clone()
        } else {
            imported.game_dir
        };
        next.paths.larp_exe = dest
            .install_dir
            .as_ref()
            .map_or_else(|| current.larp_exe.clone(), |dir| dir.join("vodka.exe"));
        next.paths.data_dir = dest.data_dir.clone().unwrap_or_else(|| current.data_dir.clone());
        next.paths.cache_dir = dest.cache_dir.clone().unwrap_or_else(|| current.cache_dir.clone());
        next.paths.bindings = dest.bindings.clone().unwrap_or_else(|| current.bindings.clone());
        next.paths.shader_replace = if dest.install_dir.is_some() {
            PathBuf::new()
        } else {
            current.shader_replace.clone()
        };
        if let Some(mods) = &dest.mods_dir {
            let runtime = dest
                .install_dir
                .as_deref()
                .or_else(|| next.paths.larp_exe.parent());
            let default = runtime.map(|dir| dir.join("mods"));
            next.paths.mods_dir = if default.as_ref() == Some(mods) {
                PathBuf::new()
            } else {
                mods.clone()
            };
        } else {
            next.paths.mods_dir = current.mods_dir.clone();
        }

        let launch = &mut next.launch;
        // Never retain a DLL path into the old installation. An empty path
        // auto-resolves MFGUnlocker beside the active RAZKA runtime or game.
        launch.mfg_unlocker = PathBuf::new();
        if !matches!(launch.console.as_str(), "series-x" | "series-s") {
            launch.console = self.launch.console.clone();
        }
        if launch.resolution != DEFAULT
            && !SETTINGS.iter().any(|def| {
                def.key == "resolution" && def.choices.iter().any(|c| c.text == launch.resolution)
            })
        {
            launch.resolution = self.launch.resolution.clone();
        }
        if !matches!(launch.dlss_preset.as_str(), "default" | "M" | "L" | "K" | "J" | "E" | "D" | "C" | "B" | "A") {
            launch.dlss_preset = DEFAULT.into();
        }
        if !matches!(launch.dlss_int8.as_str(), "off" | "auto-precision" | "auto-performance" | "m-int8" | "m-perf" | "l-int8" | "l-perf") {
            launch.dlss_int8 = "off".into();
        }
        if !matches!(launch.rt.as_str(), "hardware" | "off") {
            launch.rt = "hardware".into();
        }
        if !matches!(launch.prepare_mode.as_str(), "full" | "balanced" | "fast") {
            launch.prepare_mode = "full".into();
        }
        launch.subrender_workers = launch.subrender_workers.clamp(5, 8);
        if launch.mip_bias.is_some_and(|v| !v.is_finite()) {
            launch.mip_bias = None;
        }
        for budget in [&mut launch.stream_budget, &mut launch.card_budget] {
            if budget.is_some_and(|v| !(1..=(u64::MAX >> 20)).contains(&v)) {
                *budget = None;
            }
        }
        if launch.dstorage_cache_gb.is_some_and(|v| v == 0 || v > (u64::MAX >> 30)) {
            launch.dstorage_cache_gb = None;
        }
        if !SUPPORTED_LANGUAGES.contains(&next.language.as_str()) {
            next.language = default_language();
        }
        if !SUPPORTED_GAME_LANGUAGES.contains(&launch.game_language.as_str()) {
            launch.game_language = "auto".into();
        }
        if !matches!(
            next.theme.preset.as_str(),
            "radeon" | "ember" | "obsidian" | "paper" | "zinc" | "chalk"
        ) {
            next.theme.preset = self.theme.preset.clone();
        }
        next.theme.colors.retain(|key, value| {
            let digits = value.strip_prefix('#').unwrap_or("");
            THEME_TOKENS.contains(&key.as_str())
                && digits.len() == 6
                && digits.bytes().all(|b| b.is_ascii_hexdigit())
        });

        if amd {
            if launch.use_mfg_unlocker || !launch.mfg_unlocker.as_os_str().is_empty() {
                launch.use_mfg_unlocker = false;
                launch.mfg_unlocker = PathBuf::new();
                adjustments.push("launcher.useMfgUnlocker: on → off".into());
            }
            if launch.dlss_int8 != "off" {
                adjustments.push(format!("launcher.dlssInt8: {} → off", launch.dlss_int8));
                launch.dlss_int8 = "off".into();
            }
            if launch.dlss_preset != DEFAULT {
                adjustments.push(format!("launcher.dlssPreset: {} → default", launch.dlss_preset));
                launch.dlss_preset = DEFAULT.into();
            }
        }
        next.validate()?;
        Ok(next)
    }

    pub fn validate(&self) -> Result<()> {
        let options = &self.launch;
        ensure!(
            matches!(options.console.as_str(), "series-x" | "series-s"),
            "Choose a console"
        );
        ensure!(
            matches!(options.fsr_version.as_str(), "auto" | "3.1" | "4"),
            "Choose a supported FidelityFX version"
        );
        ensure!(
            matches!(options.gpu_profile.as_str(), "auto" | "rdna3" | "rdna4"),
            "Choose Auto, RDNA 3, or RDNA 4 for the GPU profile"
        );
        ensure!(
            self.radeon.chill_min <= self.radeon.chill_max
                && self.radeon.chill_max <= 1000,
            "Radeon Chill frame limits must be between 0 and 1000 FPS"
        );
        ensure!(
            options.resolution == DEFAULT
                || SETTINGS.iter().any(|def| {
                    def.key == "resolution"
                        && def
                            .choices
                            .iter()
                            .any(|choice| choice.text == options.resolution)
                }),
            "Choose a supported resolution"
        );
        ensure!(
            matches!(
                options.dlss_preset.as_str(),
                "default" | "M" | "L" | "K" | "J" | "E" | "D" | "C" | "B" | "A"
            ),
            "Choose a supported DLSS preset"
        );
        ensure!(
            matches!(
                options.dlss_int8.as_str(),
                "off"
                    | "auto-precision"
                    | "auto-performance"
                    | "m-int8"
                    | "m-perf"
                    | "l-int8"
                    | "l-perf"
            ),
            "Choose a supported DLSS INT8 mode"
        );
        ensure!(
            matches!(options.rt.as_str(), "hardware" | "off"),
            "Choose a ray tracing mode"
        );
        ensure!(
            SUPPORTED_LANGUAGES.contains(&self.language.as_str()),
            "Choose a supported launcher language"
        );
        ensure!(
            SUPPORTED_GAME_LANGUAGES.contains(&options.game_language.as_str()),
            "Choose a supported game language"
        );
        ensure!(
            options.mip_bias.is_none_or(f32::is_finite),
            "Mip bias must be a finite number"
        );
        ensure!(
            matches!(options.prepare_mode.as_str(), "full" | "balanced" | "fast"),
            "Choose a supported shader preparation mode"
        );
        ensure!(
            (5..=8).contains(&options.subrender_workers),
            "Subrender workers must be between 5 and 8"
        );
        for (label, value) in [
            ("Stream budget", options.stream_budget),
            ("Card budget", options.card_budget),
        ] {
            ensure!(
                value.is_none_or(|amount| (1..=(u64::MAX >> 20)).contains(&amount)),
                "{label} must be a positive number of MB"
            );
        }
        ensure!(
            options
                .dstorage_cache_gb
                .is_none_or(|amount| amount <= (u64::MAX >> 30)),
            "DirectStorage cache cap is too large"
        );
        ensure!(
            matches!(
                self.theme.preset.as_str(),
                "radeon" | "ember" | "obsidian" | "paper" | "zinc" | "chalk"
            ),
            "Unknown theme"
        );
        for (key, value) in &self.theme.colors {
            let digits = value.strip_prefix('#').unwrap_or("");
            ensure!(
                THEME_TOKENS.contains(&key.as_str())
                    && digits.len() == 6
                    && digits.bytes().all(|digit| digit.is_ascii_hexdigit()),
                "Invalid theme color {key}"
            );
        }
        Ok(())
    }
}

/// Read paths from either current `launcher-config.json` or the older
/// `launcher-settings.json` name without saving or migrating the legacy file.
pub fn read_legacy_paths(path: &Path) -> Option<Paths> {
    let bytes = fs::read(path).ok()?;
    let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    let value: serde_json::Value = serde_json::from_slice(json).ok()?;
    if value.as_object()?.contains_key("paths") {
        serde_json::from_value::<Config>(value).ok().map(|config| config.paths)
    } else {
        serde_json::from_value::<Paths>(value).ok()
    }
}

pub fn absolute(path: &Path) -> Result<PathBuf> {
    ensure!(path.is_absolute(), "Choose an absolute path");
    // Keep the user-facing Windows path syntax for arguments and environment variables.
    Ok(path.to_owned())
}

fn is_in_source_tree(path: &Path) -> bool {
    path.ancestors().any(|dir| dir.join(".larp-root").is_file())
}

pub fn writable_dir(path: &Path) -> Result<PathBuf> {
    let path = absolute(path)?;
    let parent = path
        .ancestors()
        .find(|dir| dir.exists())
        .context("This drive does not exist")?;
    let resolved = parent.canonicalize()?;
    ensure!(resolved.is_dir(), "{} is a file", parent.display());
    ensure!(
        !is_in_source_tree(&resolved),
        "Choose a folder outside the LARP source tree"
    );
    Ok(path)
}

/// `<dir>/<name>` when `dir` is absolute and already holds that folder:
/// the `data` and `cache` folders of a packaged or portable install.
fn existing_subdir(dir: &Path, name: &str) -> Option<PathBuf> {
    let sub = dir.join(name);
    (sub.is_absolute() && sub.is_dir()).then_some(sub)
}

pub fn data_dir(path: &Path) -> Result<PathBuf> {
    let dir = writable_dir(path)?;
    writable_dir(&dir.join("7952987A"))?;
    Ok(dir)
}

pub fn is_launcher_exe(path: &Path) -> bool {
    let by_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| {
            n.eq_ignore_ascii_case("razka-launcher.exe")
                || n.eq_ignore_ascii_case("vodka-launcher.exe")
                || n.eq_ignore_ascii_case("larp-launcher.exe")
        });
    if by_name {
        return true;
    }
    if let (Ok(given), Ok(current)) = (path.canonicalize(), std::env::current_exe().and_then(|p| p.canonicalize())) {
        return given == current;
    }
    false
}

pub fn validate_path(key: &str, path: &Path) -> Result<()> {
    match key {
        "gameDir" => {
            ensure!(
                absolute(path)?.join(GAME_EXE).is_file(),
                "Select the folder containing {GAME_EXE}"
            );
        }
        "larpExe" => {
            ensure!(
                absolute(path)?.is_file()
                    && path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")),
                "Select the RAZKA executable (vodka.exe)"
            );
            ensure!(
                !is_launcher_exe(path),
                "That is the launcher itself (razka-launcher.exe). Select vodka.exe instead."
            );
        }
        "dataDir" => {
            data_dir(path)?;
        }
        "cacheDir" => {
            writable_dir(path)?;
        }
        "modsDir" => {
            ensure!(
                path.as_os_str().is_empty() || absolute(path)?.is_dir(),
                "Select a mods folder"
            );
        }
        "shaderReplace" => {
            ensure!(
                path.as_os_str().is_empty() || absolute(path)?.is_dir(),
                "Select a shader replacement folder"
            );
        }
        "bindings" | "mfgUnlocker" => {
            let ext = if key == "bindings" { "ini" } else { "dll" };
            ensure!(
                path.as_os_str().is_empty()
                    || (absolute(path)?.is_file()
                        && path
                            .extension()
                            .is_some_and(|given| given.eq_ignore_ascii_case(ext))),
                "Select an existing .{ext} file"
            );
        }
        _ => anyhow::bail!("Unknown path field"),
    }
    Ok(())
}

pub fn migrate_core_exe(paths: &mut Paths, beside: Option<&Path>) -> bool {
    let is_legacy_name = paths
        .larp_exe
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("larp.exe"));
    if is_legacy_name
        && let Some(parent) = paths.larp_exe.parent()
    {
        let sibling = parent.join("vodka.exe");
        if sibling.is_file() {
            paths.larp_exe = sibling;
            return true;
        }
    }
    if (paths.larp_exe.as_os_str().is_empty() || !paths.larp_exe.is_file())
        && let Some(dir) = beside
    {
        let beside_vodka = dir.join("vodka.exe");
        if beside_vodka.is_file() {
            paths.larp_exe = beside_vodka;
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playstation_input_migrates_the_checkbox_and_round_trips_one_choice() {
        use PlayStationInput::{Auto, Native, Sdl};
        for (json, expected) in [
            (r#"{}"#, Auto),
            (r#"{"launch":{}}"#, Auto),
            (r#"{"launch":{"dsPreferNative":false}}"#, Auto),
            (r#"{"launch":{"dsPreferNative":true}}"#, Native),
            (r#"{"launch":{"dsPreferNative":true,"dsInput":"sdl"}}"#, Sdl),
            (r#"{"launch":{"dsInput":"auto","dsPreferNative":true}}"#, Auto),
        ] {
            let config: Config = serde_json::from_str(json).unwrap();
            assert_eq!(config.launch.ds_input, expected);
        }
        let mut config = Config::default();
        config.launch.ds_triggers = false;
        config.launch.ds_haptics = false;
        config.launch.ds_trigger_strength = "weak".into();
        config.launch.ds_lightbar = "amber".into();
        for (mode, value) in [(Native, "native"), (Sdl, "sdl"), (Auto, "auto")] {
            config.launch.ds_input = mode;
            config.validate().unwrap();
            let saved = serde_json::to_value(&config).unwrap();
            assert_eq!(saved["launch"]["dsInput"], value);
            assert!(saved["launch"].get("dsPreferNative").is_none());
            assert_eq!(serde_json::from_value::<Config>(saved).unwrap(), config);
        }
    }

    #[test]
    fn old_configs_keep_full_preparation_and_modes_round_trip() {
        let mut config: Config = serde_json::from_str(r#"{"launch": {"lazyPipelines": true}}"#).unwrap();
        assert_eq!(config.launch.prepare_mode, "full");
        for mode in ["fast", "balanced", "full"] {
            config.launch.prepare_mode = mode.into();
            config.validate().unwrap();
            let saved = serde_json::to_value(&config).unwrap();
            assert_eq!(saved["launch"]["prepareMode"], mode);
            let restored = serde_json::from_value::<Config>(saved).unwrap();
            assert_eq!(restored.launch.prepare_mode, mode);
            assert!(restored.launch.lazy_pipelines);
        }
        config.launch.prepare_mode = "unsupported".into();
        assert!(config.validate().is_err());
    }

    #[test]
    fn gpu_profile_override_defaults_to_auto_and_is_validated() {
        let mut config: Config = serde_json::from_str(r#"{"launch": {}}"#).unwrap();
        assert_eq!(config.launch.gpu_profile, "auto");
        for profile in ["auto", "rdna3", "rdna4"] {
            config.launch.gpu_profile = profile.into();
            config.validate().unwrap();
            let saved = serde_json::to_value(&config).unwrap();
            let restored: Config = serde_json::from_value(saved).unwrap();
            assert_eq!(restored.launch.gpu_profile, profile);
        }
        config.launch.gpu_profile = "not-a-profile".into();
        assert!(config.validate().is_err());
    }

    #[test]
    fn dlss_int8_defaults_to_off_and_validates_modes() {
        let mut config: Config =
            serde_json::from_str(r#"{"launch": {"dlssPreset": "K"}}"#).unwrap();
        assert_eq!(config.launch.dlss_int8, "off");
        for mode in [
            "off",
            "auto-precision",
            "auto-performance",
            "m-int8",
            "m-perf",
            "l-int8",
            "l-perf",
        ] {
            config.launch.dlss_int8 = mode.into();
            config.validate().unwrap();
        }
        config.launch.dlss_int8 = "unsupported".into();
        assert_eq!(
            config.validate().unwrap_err().to_string(),
            "Choose a supported DLSS INT8 mode"
        );
    }

    #[test]
    fn launcher_language_follows_windows_unless_explicitly_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("launcher-config.json");
        for (json, expected) in [
            ("{}", "auto"),
            (r#"{"language":"en"}"#, "en"),
            (r#"{"language":"ar"}"#, "ar"),
            (r#"{"language":"unknown"}"#, "auto"),
        ] {
            fs::write(&path, json).unwrap();
            let config = Config::load(dir.path()).unwrap();
            assert_eq!(config.language, expected);
            assert_eq!(config.launch.game_language, "auto");
            config.validate().unwrap();
        }
    }

    #[test]
    fn loads_a_config_saved_with_a_utf8_bom() {
        // Windows PowerShell and older Notepad write UTF-8 with a byte order mark.
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("launcher-config.json"),
            "\u{feff}{\"language\":\"de\",\"launch\":{\"console\":\"series-x\"}}",
        )
        .unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!(loaded.language, "de");
        assert_eq!(loaded.launch.console, "series-x");
    }

    #[test]
    fn migrates_legacy_rt_off_to_hardware() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("launcher-config.json"),
            r#"{"launch": {"rt": "off"}}"#,
        )
        .unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!(loaded.launch.rt, "hardware");
    }

    #[test]
    fn migrates_legacy_larp_exe_to_vodka_exe() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join("larp.exe");
        let vodka = dir.path().join("vodka.exe");
        fs::write(&legacy, b"old").unwrap();
        fs::write(&vodka, b"new").unwrap();
        let mut paths = Paths {
            larp_exe: legacy,
            ..Paths::default()
        };
        assert!(migrate_core_exe(&mut paths, None));
        assert_eq!(paths.larp_exe, vodka);
    }

    #[test]
    fn legacy_import_rebinds_paths_and_only_disables_nvidia_options_on_amd() {
        let dir = tempfile::tempdir().unwrap();
        let mut current = Config::default();
        current.paths.larp_exe = dir.path().join("RAZKA/vodka.exe");
        current.paths.data_dir = dir.path().join("RAZKA/data");
        current.paths.cache_dir = dir.path().join("RAZKA/cache");
        current.paths.bindings = dir.path().join("RAZKA/bindings.ini");
        current.language = "en".into();
        current.theme.preset = "ember".into();
        let paths_only = dir.path().join("launcher-settings.json");
        fs::write(
            &paths_only,
            format!(r#"{{"dataDir":{}}}"#, serde_json::to_string(&dir.path().join("old/data")).unwrap()),
        )
        .unwrap();
        assert_eq!(
            read_legacy_paths(&paths_only).unwrap().data_dir,
            dir.path().join("old/data")
        );
        let mut adjustments = Vec::new();
        let unchanged = current
            .for_legacy_import(&fs::read(&paths_only).unwrap(), &ImportedPaths::default(), false, &mut adjustments)
            .unwrap();
        assert_eq!(unchanged.language, "en");
        assert_eq!(unchanged.theme.preset, "ember");
        assert!(unchanged.launch.use_mfg_unlocker);

        let legacy = serde_json::to_vec(&serde_json::json!({
            "language": "fr",
            "paths": { "dataDir": "relative/is/not/accepted" },
            "launch": {
                "console": "series-x",
                "dlssPreset": "K",
                "dlssInt8": "m-perf",
                "useMfgUnlocker": true,
                "mfgUnlocker": dir.path().join("old/mfg/MFGUnlocker.dll"),
                "mipBias": -0.5
            },
            "theme": { "preset": "paper" }
        }))
        .unwrap();
        let dest = ImportedPaths {
            data_dir: Some(dir.path().join("new/data")),
            cache_dir: Some(dir.path().join("new/cache")),
            bindings: Some(dir.path().join("new/bindings.ini")),
            ..ImportedPaths::default()
        };
        let mut adjustments = Vec::new();
        let amd = current
            .for_legacy_import(&legacy, &dest, true, &mut adjustments)
            .unwrap();
        assert_eq!(amd.language, "fr");
        assert_eq!(amd.theme.preset, "paper");
        assert_eq!(amd.launch.console, "series-x");
        assert_eq!(amd.launch.mip_bias, Some(-0.5));
        assert_eq!(amd.launch.dlss_preset, DEFAULT);
        assert_eq!(amd.launch.dlss_int8, "off");
        assert!(!amd.launch.use_mfg_unlocker);
        assert!(amd.launch.mfg_unlocker.as_os_str().is_empty());
        assert_eq!(amd.paths.data_dir, dir.path().join("new/data"));
        assert_eq!(adjustments.len(), 3);

        let nvidia = current
            .for_legacy_import(&legacy, &dest, false, &mut Vec::new())
            .unwrap();
        assert_eq!(nvidia.launch.dlss_preset, "K");
        assert_eq!(nvidia.launch.dlss_int8, "m-perf");
        assert!(nvidia.launch.use_mfg_unlocker);
        assert!(nvidia.launch.mfg_unlocker.as_os_str().is_empty());
    }

    #[test]
    fn config_round_trips_paths_launch_and_palette() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::initial(dir.path());
        config.launch.resolution = "2560x1440".into();
        config.launch.card_budget = Some(6144);
        config.theme.preset = "paper".into();
        config
            .theme
            .colors
            .insert("accent".into(), "#333333".into());
        config.save(dir.path()).unwrap();
        assert_eq!(Config::load(dir.path()).unwrap(), config);
        config
            .theme
            .colors
            .insert("accent".into(), "#xyzxyz".into());
        assert!(config.save(dir.path()).is_err());
        assert_eq!(
            Config::load(dir.path()).unwrap().theme.colors["accent"],
            "#333333"
        );
    }

    #[test]
    fn existing_subdir_finds_portable_folders_only_when_present() {
        let install = tempfile::tempdir().unwrap();
        fs::create_dir(install.path().join("cache")).unwrap();
        fs::write(install.path().join("data"), b"").unwrap();

        assert_eq!(
            existing_subdir(install.path(), "cache"),
            Some(install.path().join("cache"))
        );
        assert_eq!(
            existing_subdir(install.path(), "data"),
            None,
            "a file is not a folder"
        );
        assert_eq!(existing_subdir(install.path(), "missing"), None);
        assert_eq!(
            existing_subdir(Path::new(""), "src"),
            None,
            "an unset directory never resolves against the working directory"
        );
    }
}
