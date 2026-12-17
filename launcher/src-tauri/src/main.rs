#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bindings;
mod config;
mod cpu;
mod hardware;
mod legacy_migration;
mod mods;
mod mod_catalog;
mod pcsetup;
mod process;
mod runtimes;
mod save_import;
mod settings;
mod updater;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}},
};

use anyhow::{Context, Result, ensure};
use config::{Config, LaunchOptions, validate_path};
use serde::Serialize;
use settings::Values;
use tauri::{AppHandle, Manager, State, WindowEvent, async_runtime};

#[derive(Clone)]
struct Launcher {
    base: PathBuf,
    azkar: bool,
    operations: Arc<Mutex<()>>,
    settings_io: Arc<Mutex<bool>>,
    runner: process::Runner,
}

type Reply<T> = std::result::Result<T, String>;

fn reply<T>(result: Result<T>) -> Reply<T> {
    result.map_err(|error| format!("{error:#}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Bootstrap {
    app_version: String,
    azkar: bool,
    system_language: Option<String>,
    config: Config,
    config_path: PathBuf,
    default_launch: LaunchOptions,
    single_key_actions: &'static [&'static str],
    definitions: Vec<settings::Definition>,
    notice: Option<String>,
}

#[tauri::command]
fn bootstrap(state: State<'_, Launcher>) -> Bootstrap {
    let (mut config, notice) = match Config::load(&state.base) {
        Ok(config) => (config, None),
        Err(error) => (Config::initial(&state.base), Some(format!("{error:#}"))),
    };
    apply_azkar_defaults(
        &mut config,
        &state.base,
        state.azkar && (notice.is_some() || !state.base.join("launcher-config.json").exists()),
    );
    Bootstrap {
        app_version: updater::CURRENT_VERSION.to_owned(),
        azkar: state.azkar,
        system_language: config::system_language(),
        config,
        config_path: state.base.join("launcher-config.json"),
        default_launch: LaunchOptions::default(),
        single_key_actions: bindings::SINGLE_KEY_ACTIONS,
        definitions: settings::definitions(),
        notice,
    }
}

fn apply_azkar_defaults(config: &mut Config, base: &Path, fresh: bool) {
    if fresh {
        config.paths.data_dir = base.join("data");
        config.paths.cache_dir = base.join("cache");
    }
}

#[test]
fn azkar_defaults_are_local_and_existing_paths_are_preserved() {
    let base = Path::new("azkar-fixture");
    let mut config = Config::default();
    config.paths.data_dir = PathBuf::from("existing-data");
    config.paths.cache_dir = PathBuf::from("existing-cache");
    apply_azkar_defaults(&mut config, base, false);
    assert_eq!(config.paths.data_dir, PathBuf::from("existing-data"));
    assert_eq!(config.paths.cache_dir, PathBuf::from("existing-cache"));
    apply_azkar_defaults(&mut config, base, true);
    assert_eq!(config.paths.data_dir, base.join("data"));
    assert_eq!(config.paths.cache_dir, base.join("cache"));
}

#[tauri::command]
fn hardware_info() -> hardware::Hardware {
    hardware::detect()
}

#[tauri::command]
fn video_memory_info() -> Option<hardware::VideoMemory> {
    hardware::video_memory()
}

#[tauri::command]
fn check_path(key: String, path: PathBuf) -> Reply<()> {
    reply(validate_path(&key, &path))
}

// The mutex serializes saves. A transition to frozen waits for the last
// writer, then releases the mutex so a late IPC cannot block the UI thread
// (including CloseRequested) during a download.
fn settings_write(io: &Mutex<bool>) -> Reply<std::sync::MutexGuard<'_, bool>> {
    let frozen = io.lock().unwrap();
    if *frozen {
        return Err("An update is in progress".into());
    }
    Ok(frozen)
}

fn freeze_for_update<T>(io: &Mutex<bool>, update: impl FnOnce() -> Result<T>) -> Result<T> {
    *io.lock().unwrap() = true;
    let result = update();
    // On success the replacement process owns settings from now on.
    if result.is_err() {
        *io.lock().unwrap() = false;
    }
    result
}

#[test]
fn updater_drains_saves_rejects_late_writes_and_reopens_only_on_failure() {
    let io = Mutex::new(false);
    let writer = settings_write(&io).unwrap();
    std::thread::scope(|scope| {
        let child = scope.spawn(|| freeze_for_update(&io, || -> Result<()> {
            assert!(settings_write(&io).is_err());
            anyhow::bail!("simulated update failure")
        }));
        assert!(!child.is_finished());
        drop(writer);
        assert!(child.join().unwrap().is_err());
    });
    assert!(settings_write(&io).is_ok());
    freeze_for_update(&io, || Ok(())).unwrap();
    assert!(settings_write(&io).is_err());
}

#[tauri::command]
fn save_config(state: State<'_, Launcher>, config: Config) -> Reply<()> {
    let _lock = settings_write(&state.settings_io)?;
    reply(config.save(&state.base))
}

#[tauri::command]
fn load_settings(state: State<'_, Launcher>, data_dir: PathBuf) -> Reply<Values> {
    let _lock = state.settings_io.lock().unwrap();
    reply(config::data_dir(&data_dir).and_then(|dir| settings::load(&dir)))
}

#[tauri::command]
fn save_settings(state: State<'_, Launcher>, data_dir: PathBuf, changes: Values) -> Reply<Values> {
    let _lock = settings_write(&state.settings_io)?;
    reply(config::data_dir(&data_dir).and_then(|dir| settings::save(&dir, &changes)))
}

#[tauri::command]
fn load_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
) -> Reply<bindings::BindingsPayload> {
    let _lock = state.settings_io.lock().unwrap();
    let target = bindings::resolve_path(&bindings_path, &game_dir, &state.base);
    reply(bindings::load(&target))
}

#[tauri::command]
fn save_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
    bindings: bindings::Bindings,
) -> Reply<bindings::BindingsPayload> {
    let _lock = settings_write(&state.settings_io)?;
    let target = bindings::resolve_path(&bindings_path, &game_dir, &state.base);
    reply(bindings::save(&target, bindings))
}

#[tauri::command]
fn reset_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
) -> Reply<bindings::BindingsPayload> {
    let _lock = settings_write(&state.settings_io)?;
    let target = bindings::resolve_path(&bindings_path, &game_dir, &state.base);
    reply(bindings::reset(&target))
}

#[tauri::command]
fn start_process(
    app: AppHandle,
    state: State<'_, Launcher>,
    config: Config,
    kind: process::Kind,
    changes: Values,
) -> Reply<()> {
    let _operation = state
        .operations
        .try_lock()
        .map_err(|_| "Runtime installation is in progress".to_owned())?;
    let _settings = state.settings_io.lock().unwrap();
    reply(state.runner.start(app, &state.base, config, kind, changes))
}

#[tauri::command]
fn stop_process(state: State<'_, Launcher>) -> Reply<()> {
    reply(state.runner.stop())
}

#[tauri::command]
async fn runtime_status(larp_exe: PathBuf) -> Reply<Vec<runtimes::Status>> {
    async_runtime::spawn_blocking(move || {
        let root = process::runtime_dir(&larp_exe).ok();
        runtimes::list(root.as_deref())
    })
    .await
    .map_err(|error| error.to_string())
}

fn runtime_operation(
    state: &Launcher,
    exe: &Path,
    action: impl FnOnce(&Path) -> Result<()>,
) -> Result<Vec<runtimes::Status>> {
    let _operation = state
        .operations
        .try_lock()
        .map_err(|_| anyhow::anyhow!("An installation is already in progress"))?;
    ensure!(
        !state.runner.busy(),
        "Stop the current LARP operation before installing runtimes"
    );
    let root = process::runtime_dir(exe)?;
    action(&root)?;
    Ok(runtimes::list(Some(&root)))
}

#[tauri::command]
async fn install_runtimes(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    id: Option<String>,
) -> Reply<Vec<runtimes::Status>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(runtime_operation(&state, &larp_exe, |root| {
            runtimes::install(&app, root, id.as_deref())
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn import_runtime(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    id: String,
    files: Vec<PathBuf>,
) -> Reply<Vec<runtimes::Status>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(runtime_operation(&state, &larp_exe, |root| {
            runtimes::import(&app, root, &id, &files)
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn check_update(state: State<'_, Launcher>) -> Reply<updater::UpdateInfo> {
    ensure_updates_allowed(state.azkar)?;
    async_runtime::spawn_blocking(|| reply(updater::check()))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn previous_releases(state: State<'_, Launcher>) -> Reply<Vec<updater::UpdateInfo>> {
    ensure_updates_allowed(state.azkar)?;
    async_runtime::spawn_blocking(|| reply(updater::previous_releases()))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    version: Option<String>,
) -> Reply<updater::UpdateInfo> {
    ensure_updates_allowed(state.azkar)?;
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply((|| {
            let _operation = state
                .operations
                .try_lock()
                .map_err(|_| anyhow::anyhow!("Another installation or update is already in progress"))?;
            ensure!(
                !state.runner.busy(),
                "Stop RAZKA before installing an update"
            );
            freeze_for_update(&state.settings_io, || {
                updater::install_and_restart(&app, &state.base, &larp_exe, version.as_deref())
            })
        })())
    })
    .await
    .map_err(|error| error.to_string())?
}

fn ensure_updates_allowed(azkar: bool) -> Reply<()> {
    if azkar {
        Err(
            "AZKAR is portable and cannot be updated in place. Extract a new build separately."
                .into(),
        )
    } else {
        Ok(())
    }
}

#[test]
fn azkar_update_commands_are_disabled_without_affecting_stable() {
    assert!(ensure_updates_allowed(true).is_err());
    assert!(ensure_updates_allowed(false).is_ok());
}

/// Community links the launcher may open. Only these fixed URLs are accepted.
const COMMUNITY_LINKS: &[(&str, &str)] = &[
    ("github", "https://github.com/NuxsGit/RAZKA"),
    ("kofi", "https://ko-fi.com/benuuk47"),
    ("issues", "https://github.com/NuxsGit/RAZKA/issues"),
    ("adrenalin", "https://www.amd.com/en/products/software/adrenalin.html"),
    ("larpcity-releases", "https://github.com/larpcity/larp/releases"),
];

/// The folder `vodka.exe` runs from (its runtimes and shader replacements), or the
/// launcher's own folder when vodka.exe is not chosen yet.
fn runtime_root(state: &Launcher, config: &Config) -> PathBuf {
    process::runtime_dir(&config.paths.larp_exe).unwrap_or_else(|_| state.base.clone())
}

#[tauri::command]
async fn pc_checks(state: State<'_, Launcher>, config: Config, console: String, texture: String) -> Reply<Vec<pcsetup::Check>> {
    let root = runtime_root(&state, &config);
    async_runtime::spawn_blocking(move || pcsetup::run_checks(&config, &root, &console, &texture))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn pc_fix(state: State<'_, Launcher>, config: Config, id: String) -> Reply<String> {
    let root = runtime_root(&state, &config);
    let result = async_runtime::spawn_blocking(move || pcsetup::apply(&id, &config, &root))
        .await
        .map_err(|error| error.to_string())?;
    reply(result)
}

#[tauri::command]
fn find_saves(data_dir: PathBuf, extra: Option<PathBuf>) -> Vec<pcsetup::SaveSource> {
    pcsetup::find_saves(&data_dir, extra.as_deref())
}

#[tauri::command]
fn import_saves(state: State<'_, Launcher>, source: PathBuf, data_dir: PathBuf) -> Reply<String> {
    // Match start_process's lock order and hold both locks through the swap.
    let _operation = state
        .operations
        .try_lock()
        .map_err(|_| "Another launcher operation is in progress".to_owned())?;
    let _settings = state.settings_io.lock().unwrap();
    if state.runner.busy() {
        return Err("Stop the current operation before importing saves.".into());
    }
    reply(save_import::import_saves(&source, &data_dir))
}

fn legacy_scan_context(state: &Launcher, config: &Config) -> Result<legacy_migration::ScanContext> {
    let current_exe = std::env::current_exe().context("Locating the running launcher")?;
    let runtime = runtime_root(state, config);
    let mods_dir = if config.paths.mods_dir.as_os_str().is_empty() {
        runtime.join("mods")
    } else {
        config.paths.mods_dir.clone()
    };
    Ok(legacy_migration::ScanContext {
        current_exe,
        base: state.base.clone(),
        data_dir: config.paths.data_dir.clone(),
        cache_dir: config.paths.cache_dir.clone(),
        mods_dir,
        local_app_data: std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
        roaming_app_data: std::env::var_os("APPDATA").map(PathBuf::from),
    })
}

#[tauri::command]
async fn detect_legacy_installs(
    state: State<'_, Launcher>,
    extra: Option<PathBuf>,
) -> Reply<Vec<legacy_migration::LegacyInstall>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply((|| {
            let config = Config::load(&state.base).unwrap_or_else(|_| Config::initial(&state.base));
            let scan = legacy_scan_context(&state, &config)?;
            Ok(legacy_migration::detect(&scan, extra.as_deref()))
        })())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn migrate_legacy_install(
    state: State<'_, Launcher>,
    options: legacy_migration::MigrationOptions,
) -> Reply<legacy_migration::MigrationReport> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply((|| {
            let _operation = state
                .operations
                .try_lock()
                .map_err(|_| anyhow::anyhow!("Another launcher operation is in progress"))?;
            ensure!(
                !state.runner.busy(),
                "Stop the current operation before importing an installation"
            );
            let _settings = settings_write(&state.settings_io)
                .map_err(|error| anyhow::anyhow!(error))?;
            let config = Config::load(&state.base)?;
            let scan = legacy_scan_context(&state, &config)?;
            let amd = hardware::detect().vendor_id == Some(0x1002);
            legacy_migration::migrate(
                &legacy_migration::MigrateContext { scan, config, amd },
                &options,
            )
        })())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn mod_catalog() -> Reply<Vec<mod_catalog::CatalogMod>> {
    async_runtime::spawn_blocking(|| reply(mod_catalog::fetch()))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
fn open_mod_releases(repo: String) -> Reply<()> {
    reply((|| {
        ensure!(mod_catalog::valid_repo(&repo), "Invalid repository name");
        let explorer = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("The Windows folder could not be located")?
            .join("explorer.exe");
        process::command(explorer)
            .arg(format!("https://github.com/{repo}/releases"))
            .spawn()
            .context("Opening mod releases")?;
        Ok(())
    })())
}

#[tauri::command]
fn open_link(name: String) -> Reply<()> {
    reply((|| {
        let url = COMMUNITY_LINKS
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, url)| *url)
            .context("Unknown link")?;
        let explorer = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("The Windows folder could not be located")?
            .join("explorer.exe");
        process::command(explorer)
            .arg(url)
            .spawn()
            .context("Opening the link in your browser")?;
        Ok(())
    })())
}

/// Opens the installed AMD control panel; RAZKA never edits undocumented
/// Adrenalin registry values or claims that driver-only toggles were applied.
#[tauri::command]
fn open_radeon_software() -> Reply<()> {
    reply((|| {
        let roots = ["ProgramFiles", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from);
        let exe = roots
            .flat_map(|root| {
                [
                    root.join("AMD/CNext/CNext/RadeonSoftware.exe"),
                    root.join("AMD/CNext/CNext/AMDRadeonSoftware.exe"),
                ]
            })
            .find(|path| path.is_file())
            .context("AMD Software: Adrenalin Edition is not installed in its standard folder")?;
        process::command(exe)
            .spawn()
            .context("Opening AMD Software: Adrenalin Edition")?;
        Ok(())
    })())
}

#[tauri::command]
fn list_mods(config: Config) -> mods::ModList {
    mods::list(&config)
}

// Serialize changes with Play, shader preparation, save imports and updates.
fn change_mod<T>(state: &Launcher, change: impl FnOnce() -> Result<T>) -> Reply<T> {
    let _operation = state.operations.try_lock()
        .map_err(|_| "Another launcher operation is in progress".to_owned())?;
    if state.runner.busy() {
        return Err("Stop the current operation before changing mods.".into());
    }
    reply(change())
}

#[tauri::command]
fn check_mods_dir(config: Config, path: PathBuf) -> Reply<PathBuf> {
    reply(mods::validate_extra_dir(&config, &path))
}

#[tauri::command]
fn import_mods(state: State<'_, Launcher>, config: Config, files: Vec<PathBuf>) -> Reply<usize> {
    change_mod(&state, || mods::import_files(&config, &files))
}

#[tauri::command]
fn toggle_mod(state: State<'_, Launcher>, config: Config, path: PathBuf, enabled: bool) -> Reply<PathBuf> {
    change_mod(&state, || mods::set_enabled(&config, &path, enabled))
}

#[tauri::command]
fn toggle_vise(state: State<'_, Launcher>, config: Config, enabled: bool) -> Reply<()> {
    change_mod(&state, || mods::set_vise_enabled(&config, enabled))
}

#[tauri::command]
fn toggle_vise_item(state: State<'_, Launcher>, config: Config, kind: String, name: String, enabled: bool) -> Reply<()> {
    change_mod(&state, || mods::set_vise_item_enabled(&config, &kind, &name, enabled))
}

#[tauri::command]
fn open_mods_folder(config: Config, kind: String) -> Reply<()> {
    reply((|| {
        let dir = mods::open_target(&config, &kind)?;
        open_directory(&dir)
    })())
}

fn open_directory(path: &Path) -> Result<()> {
    let explorer = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .context("The Windows folder could not be located")?
        .join("explorer.exe");
    process::command(explorer)
        .arg(path)
        .spawn()
        .with_context(|| format!("Opening {}", path.display()))?;
    Ok(())
}

#[tauri::command]
fn open_logs(state: State<'_, Launcher>) -> Reply<()> {
    let logs = state.base.join("logs");
    reply(fs::create_dir_all(&logs).context("Creating the logs folder").and_then(|_| open_directory(&logs)))
}

#[tauri::command]
fn open_cache(path: PathBuf) -> Reply<()> {
    reply((|| {
        validate_path("cacheDir", &path)?;
        ensure!(path.is_dir(), "The cache folder does not exist yet. Prepare shaders first.");
        open_directory(&path)
    })())
}

#[test]
fn open_cache_rejects_missing_or_relative_paths_without_creating_them() {
    let temp = tempfile::tempdir().unwrap();
    let missing = temp.path().join("missing");
    assert!(open_cache(missing.clone()).is_err());
    assert!(!missing.exists());
    assert!(open_cache(PathBuf::from(".")).is_err());
}

/// The build's identity (`build.rs`), kept in the executable as
/// `VODKA-BUILD-ID:<id>;` for scripts/build-release.ps1 to check.
#[used]
static BUILD_ID: &str = concat!("VODKA-BUILD-ID:", env!("VODKA_BUILD_ID"), ";");

#[cfg(windows)]
fn window_error_message(error: &str, runtime_available: bool) -> String {
    let mut message = format!("RAZKA could not open the launcher window.\n\n{error}");
    if !runtime_available {
        message.push_str(
            "\n\nThe launcher uses Microsoft Edge WebView2 to display its interface. \
             Windows could not detect the runtime. Install or repair the Evergreen WebView2 Runtime, \
             then reopen the launcher.\n\nhttps://developer.microsoft.com/en-us/microsoft-edge/webview2/",
        );
    }
    message
}

#[cfg(windows)]
fn show_window_error(error: &tauri::Error) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::{HSTRING, w};

    let message = window_error_message(&error.to_string(), tauri::webview_version().is_ok());
    // The webview failed to open, so there is no parent window or web UI to show this error.
    unsafe {
        let _ = MessageBoxW(None, &HSTRING::from(message), w!("RAZKA Launcher"), MB_OK | MB_ICONERROR);
    }
}

#[cfg(all(test, windows))]
#[test]
fn webview_guidance_only_appears_when_runtime_detection_fails() {
    let missing = window_error_message("window creation failed", false);
    assert!(missing.contains("window creation failed"));
    assert!(missing.contains("Evergreen WebView2 Runtime"));
    let other = window_error_message("access denied", true);
    assert!(other.contains("access denied"));
    assert!(!other.contains("WebView2"));
}

#[derive(Default)]
struct SplashState {
    main_ready: AtomicBool,
    finished: AtomicBool,
}

// Reveal the main window before removing the splash. If showing fails, leave
// the splash intact; the watchdog can retry instead of hiding both windows.
fn finish_splash(app: &AppHandle) -> Result<()> {
    let state = app.state::<SplashState>();
    if state.finished.load(Ordering::Acquire) {
        return Ok(());
    }
    let main = app
        .get_webview_window("main")
        .context("Main window not found")?;
    main.show()?;
    let _ = main.set_focus();
    state.finished.store(true, Ordering::Release);
    if let Some(splash) = app.get_webview_window("splashscreen") {
        let _ = splash.close();
    }
    Ok(())
}

#[tauri::command]
fn main_window_ready(
    window: tauri::WebviewWindow,
    state: State<'_, SplashState>,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Only the main window can report readiness".into());
    }
    state.main_ready.store(true, Ordering::Release);
    Ok(())
}

#[tauri::command]
fn splash_can_close(
    window: tauri::WebviewWindow,
    state: State<'_, SplashState>,
) -> Result<bool, String> {
    if window.label() != "splashscreen" {
        return Err("Only the splash window can query readiness".into());
    }
    Ok(state.main_ready.load(Ordering::Acquire))
}

#[tauri::command]
fn close_splashscreen(window: tauri::WebviewWindow, app: AppHandle) -> Result<(), String> {
    if window.label() != "splashscreen"
        || !app
            .state::<SplashState>()
            .main_ready
            .load(Ordering::Acquire)
    {
        return Err("Splash transition not ready".into());
    }
    finish_splash(&app).map_err(|error| error.to_string())
}

fn main() {
    std::hint::black_box(BUILD_ID);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            updater::cleanup_old_launcher();
            let legacy = Path::new("F:/UserData/larp-launcher");
            let portable = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(Path::to_owned))
                .filter(|dir| portable_directory(dir));
            let azkar = portable.as_ref().is_some_and(|dir| azkar_directory(dir));
            let base = if let Some(dir) = portable {
                dir
            } else if use_legacy_directory(legacy, cfg!(debug_assertions)) {
                legacy.to_owned()
            } else {
                let current = app.path().app_config_dir()?;
                if let Ok(config_root) = app.path().config_dir() {
                    // Preserve profiles created under either previous application identifier.
                    adopt_vodka_config_dir(&config_root.join("app.skuza.razka"), &current);
                    adopt_vodka_config_dir(&config_root.join("app.skuza.vodka"), &current);
                }
                current
            };
            let webview_data = base.join("webview");
            fs::create_dir_all(&webview_data)?;
            app.manage(Launcher {
                base,
                azkar,
                operations: Arc::default(),
                settings_io: Arc::default(),
                runner: process::Runner::default(),
            });
            app.manage(SplashState::default());
            let splash_config = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == "splashscreen")
                .context("Splash window configuration missing")?;
            // A missing splash must never prevent the launcher from opening.
            let splash_created = tauri::WebviewWindowBuilder::from_config(app, splash_config)
                .and_then(|builder| builder.data_directory(webview_data.clone()).build())
                .is_ok();
            let window = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == "main")
                .context("Main window configuration missing")?;
            let result = tauri::WebviewWindowBuilder::from_config(app, window)?
                .visible(!splash_created)
                .data_directory(webview_data)
                .build();
            #[cfg(windows)]
            if let Err(error) = &result {
                show_window_error(error);
            }
            result?;
            if splash_created {
                let handle = app.handle().clone();
                // Independent of both webviews: recover if JS fails or startup hangs.
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(20));
                    let _ = finish_splash(&handle);
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<Launcher>();
                // Probe the operation lock first: begin_close() latches the
                // updater's closing flag and must only run once close proceeds.
                let operation_busy = matches!(
                    state.operations.try_lock(),
                    Err(std::sync::TryLockError::WouldBlock)
                );
                if operation_busy || !updater::begin_close() {
                    api.prevent_close();
                    return;
                }
                let _ = state.runner.stop();
            }
        })
        .invoke_handler(tauri::generate_handler![
            main_window_ready,
            splash_can_close,
            close_splashscreen,
            bootstrap,
            hardware_info,
            video_memory_info,
            check_path,
            save_config,
            load_settings,
            save_settings,
            load_bindings,
            save_bindings,
            reset_bindings,
            start_process,
            stop_process,
            runtime_status,
            install_runtimes,
            import_runtime,
            check_update,
            previous_releases,
            install_update,
            open_logs,
            open_cache,
            list_mods,
            check_mods_dir,
            import_mods,
            toggle_mod,
            open_mods_folder,
            toggle_vise,
            toggle_vise_item,
            open_link,
            mod_catalog,
            open_mod_releases,
            open_radeon_software,
            pc_checks,
            pc_fix,
            find_saves,
            import_saves,
            detect_legacy_installs,
            migrate_legacy_install,
        ])
        .run(tauri::generate_context!())
        .expect("LARP Launcher failed to start");
}

// Preserve existing installations without selecting a developer-specific drive
// on a new player's PC just because a folder happens to exist there.
fn use_legacy_directory(dir: &Path, debug: bool) -> bool {
    dir.join("launcher-config.json").is_file() || (debug && dir.parent().is_some_and(Path::is_dir))
}

#[test]
fn release_only_reuses_an_existing_legacy_configuration() {
    let tmp = tempfile::tempdir().unwrap();
    let old = tmp.path().join("larp-launcher");
    assert!(use_legacy_directory(&old, true));
    assert!(!use_legacy_directory(&old, false));
    fs::create_dir(&old).unwrap();
    assert!(!use_legacy_directory(&old, false));
    fs::write(old.join("launcher-config.json"), b"{}").unwrap();
    assert!(use_legacy_directory(&old, false));
}

/// Adopt a profile from an older application identifier into the current RAZKA config directory.
/// When the new app-config dir has no `launcher-config.json` yet but the
/// previous one does, copy the profile over without overwriting anything and
/// without deleting the original folder. Best-effort: on any I/O error the
/// launcher simply starts with its defaults.
fn adopt_vodka_config_dir(previous: &Path, current: &Path) {
    if previous == current
        || current.join("launcher-config.json").is_file()
        || !previous.join("launcher-config.json").is_file()
    {
        return;
    }
    // The configuration lands first so an interrupted copy still leaves a
    // usable RAZKA profile behind; the WebView2 data (UI scale) follows.
    let from = previous.join("launcher-config.json");
    let to = current.join("launcher-config.json");
    if fs::create_dir_all(current).is_err() || fs::copy(&from, &to).is_err() {
        return;
    }
    let _ = copy_missing_tree(previous, current, 0);
}

fn copy_missing_tree(source: &Path, dest: &Path, depth: usize) -> std::io::Result<()> {
    if depth > 8 || !source.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = dest.join(entry.file_name());
        let kind = entry.file_type()?;
        // Never follow reparse points / symlinks out of the old profile.
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            copy_missing_tree(&entry.path(), &target, depth + 1)?;
        } else if kind.is_file() && !target.exists() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

#[test]
fn legacy_config_dir_is_adopted_once_without_overwriting_razka_settings() {
    let temp = tempfile::tempdir().unwrap();
    let previous = temp.path().join("app.skuza.vodka");
    let current = temp.path().join("app.nuxsdev.razka");
    fs::create_dir_all(previous.join("webview")).unwrap();
    fs::write(previous.join("launcher-config.json"), b"{\"vodka\":true}").unwrap();
    fs::write(previous.join("webview/Local Storage leveldb"), b"zoom").unwrap();

    adopt_vodka_config_dir(&previous, &current);
    assert_eq!(fs::read(current.join("launcher-config.json")).unwrap(), b"{\"vodka\":true}");
    assert_eq!(fs::read(current.join("webview/Local Storage leveldb")).unwrap(), b"zoom");
    // The legacy folder stays intact as a safety copy.
    assert!(previous.join("launcher-config.json").is_file());

    // A later launch with an existing RAZKA configuration never overwrites it.
    fs::write(current.join("launcher-config.json"), b"{\"razka\":true}").unwrap();
    fs::write(previous.join("launcher-config.json"), b"{\"changed\":true}").unwrap();
    adopt_vodka_config_dir(&previous, &current);
    assert_eq!(fs::read(current.join("launcher-config.json")).unwrap(), b"{\"razka\":true}");
    // A missing legacy profile is a no-op.
    adopt_vodka_config_dir(&temp.path().join("absent"), &current.join("other"));
    assert!(!current.join("other").exists());
}

fn azkar_directory(dir: &Path) -> bool {
    dir.join("azkar-portable.txt").is_file()
}

fn portable_directory(dir: &Path) -> bool {
    azkar_directory(dir)
        || dir.join("launcher-config.json").is_file()
        || dir.join("vodka-portable.txt").is_file()
        || dir.join("razka-portable.txt").is_file()
}

#[test]
fn portable_mode_accepts_a_marker_or_an_existing_configuration() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    assert!(!portable_directory(dir));
    fs::write(dir.join("azkar-portable.txt"), b"").unwrap();
    assert!(azkar_directory(dir));
    assert!(portable_directory(dir));
    fs::remove_file(dir.join("azkar-portable.txt")).unwrap();
    assert!(!azkar_directory(dir));
    let marker = dir.join("vodka-portable.txt");
    fs::write(&marker, b"").unwrap();
    assert!(portable_directory(dir));
    assert!(!dir.join("launcher-config.json").exists());
    fs::remove_file(&marker).unwrap();
    fs::write(dir.join("razka-portable.txt"), b"").unwrap();
    assert!(portable_directory(dir));
    fs::remove_file(dir.join("razka-portable.txt")).unwrap();
    fs::create_dir(&marker).unwrap();
    assert!(!portable_directory(dir));
    fs::write(dir.join("launcher-config.json"), b"{}").unwrap();
    assert!(portable_directory(dir));
}
