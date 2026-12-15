//! Detect VODKA, LarpCity and CNF/VIctory installations and migrate their
//! user data with a full safety backup and a rollback-capable install step.
//!
//! Discovery never follows links. Migration validates and stages every input
//! after copying the current RAZKA files to `backups/pre-migration-*`; only
//! then are same-volume renames allowed to touch active files.

use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::{
    bindings,
    config::{Config, ImportedPaths},
    save_import::{TITLE, copy_validated_saves},
    settings,
};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CacheMode {
    #[default]
    Copy,
    Link,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileStats {
    pub files: u64,
    pub bytes: u64,
}

impl FileStats {
    fn add(&mut self, other: Self) {
        self.files = self.files.saturating_add(other.files);
        self.bytes = self.bytes.saturating_add(other.bytes);
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyInstall {
    /// Canonical root used as the opaque selection token by the frontend.
    pub id: String,
    pub root: PathBuf,
    /// `VODKA Portable`, `VODKA AppData`, `LarpCity`, `CNF / VIctory`, ...
    pub kind: String,
    pub family: String,
    pub version: Option<String>,
    pub portable: bool,
    pub can_replace: bool,
    pub chosen: bool,
    pub configs: FileStats,
    pub saves: FileStats,
    pub shader_cache: FileStats,
    pub mods: FileStats,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MigrationOptions {
    pub source: PathBuf,
    pub configs: bool,
    pub saves: bool,
    pub shader_cache: bool,
    pub cache_mode: CacheMode,
    pub mods: bool,
    pub replace_launcher: bool,
}

impl Default for MigrationOptions {
    fn default() -> Self {
        Self {
            source: PathBuf::new(),
            configs: true,
            saves: true,
            shader_cache: true,
            cache_mode: CacheMode::Copy,
            mods: false,
            replace_launcher: false,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationReport {
    pub backup_dir: PathBuf,
    pub legacy_backup_dir: Option<PathBuf>,
    pub imported_files: u64,
    pub imported_bytes: u64,
    pub retained_files: u64,
    pub deployed_files: u64,
    pub categories: Vec<String>,
    pub adjustments: Vec<String>,
    pub warnings: Vec<String>,
    pub cache_mode: Option<CacheMode>,
    pub replaced_launcher: bool,
    pub install_dir: PathBuf,
    pub config: Config,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ScanContext {
    pub current_exe: PathBuf,
    pub base: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub mods_dir: PathBuf,
    pub local_app_data: Option<PathBuf>,
    pub roaming_app_data: Option<PathBuf>,
}

pub(crate) struct MigrateContext {
    pub scan: ScanContext,
    pub config: Config,
    pub amd: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Manual,
    AppData,
    Sibling,
    Parent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Vodka,
    LarpCity,
    CnfVictory,
}

#[derive(Debug)]
struct Layout {
    install: LegacyInstall,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    mods_dir: PathBuf,
    runtime_exe: Option<PathBuf>,
    settings: Option<PathBuf>,
    bindings: Option<PathBuf>,
    ultrawide: Option<PathBuf>,
    launcher_config: Option<PathBuf>,
    portable_marker: Option<PathBuf>,
    saves_dir: PathBuf,
    shaders_dir: PathBuf,
    vise: Vec<(PathBuf, PathBuf)>,
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

fn plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !linked(&m))
}

fn plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !linked(&m))
}

fn first_file(paths: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    paths.into_iter().find(|p| plain_file(p))
}

fn first_dir(paths: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    paths.into_iter().find(|p| plain_dir(p))
}

fn name_is(path: &Path, expected: &str) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(expected))
}

/// Resolve an existing alias, including the nearest existing ancestor of a
/// not-yet-created destination. This makes overlap checks work before mkdir.
fn resolved(path: &Path) -> PathBuf {
    if path.as_os_str().is_empty() {
        return PathBuf::new();
    }
    if let Ok(path) = fs::canonicalize(path) {
        return path;
    }
    let mut missing = Vec::new();
    let mut cursor = path;
    while !cursor.exists() {
        let Some(name) = cursor.file_name() else {
            break;
        };
        missing.push(name.to_owned());
        let Some(parent) = cursor.parent() else { break };
        cursor = parent;
    }
    let mut out = fs::canonicalize(cursor).unwrap_or_else(|_| cursor.to_owned());
    for part in missing.into_iter().rev() {
        out.push(part);
    }
    out
}

fn path_key(path: &Path) -> String {
    let text = resolved(path).to_string_lossy().replace('/', "\\");
    #[cfg(windows)]
    {
        text.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        text
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    !a.as_os_str().is_empty() && !b.as_os_str().is_empty() && path_key(a) == path_key(b)
}

fn inside(path: &Path, root: &Path) -> bool {
    if path.as_os_str().is_empty() || root.as_os_str().is_empty() {
        return false;
    }
    resolved(path).starts_with(resolved(root))
}

fn ensure_no_linked_ancestors(path: &Path, allow_linked_leaf: bool) -> Result<()> {
    ensure!(
        path.is_absolute() && path.parent().is_some(),
        "Choose an absolute destination path"
    );
    let mut ancestors: Vec<_> = path.ancestors().collect();
    ancestors.reverse();
    for ancestor in ancestors {
        let meta = match fs::symlink_metadata(ancestor) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => break,
            Err(e) => return Err(e).with_context(|| format!("Checking {}", ancestor.display())),
        };
        let leaf = ancestor == path;
        ensure!(
            !linked(&meta) || (leaf && allow_linked_leaf),
            "Linked destinations cannot be replaced: {}",
            ancestor.display()
        );
        if !leaf {
            ensure!(
                meta.is_dir(),
                "Destination parent is not a directory: {}",
                ancestor.display()
            );
        }
    }
    Ok(())
}

fn tree_stats(root: &Path) -> FileStats {
    let mut total = FileStats::default();
    if !plain_dir(root) {
        return total;
    }
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if linked(&meta) {
                continue;
            }
            if meta.is_dir() {
                pending.push(entry.path());
            } else if meta.is_file() {
                total.files = total.files.saturating_add(1);
                total.bytes = total.bytes.saturating_add(meta.len());
            }
        }
    }
    total
}

fn file_stats(path: &Path) -> FileStats {
    fs::symlink_metadata(path)
        .ok()
        .filter(|m| m.is_file() && !linked(m))
        .map_or(FileStats::default(), |m| FileStats {
            files: 1,
            bytes: m.len(),
        })
}

fn copy_file(source: &Path, dest: &Path) -> Result<FileStats> {
    let meta =
        fs::symlink_metadata(source).with_context(|| format!("Checking {}", source.display()))?;
    ensure!(
        meta.is_file() && !linked(&meta),
        "Expected a regular file: {}",
        source.display()
    );
    fs::create_dir_all(dest.parent().context("Destination has no parent")?)?;
    fs::copy(source, dest).with_context(|| format!("Copying {}", source.display()))?;
    Ok(FileStats {
        files: 1,
        bytes: meta.len(),
    })
}

fn copy_tree_new(source: &Path, dest: &Path) -> Result<FileStats> {
    ensure!(
        plain_dir(source),
        "Expected a regular directory: {}",
        source.display()
    );
    ensure!(
        !dest.try_exists()?,
        "Staging destination already exists: {}",
        dest.display()
    );
    let mut total = FileStats::default();
    let mut pending = vec![(source.to_owned(), dest.to_owned())];
    while let Some((from, to)) = pending.pop() {
        fs::create_dir(&to)?;
        for entry in fs::read_dir(&from)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            ensure!(
                !linked(&meta) && (meta.is_file() || meta.is_dir()),
                "Linked or special files cannot be migrated: {}",
                entry.path().display()
            );
            let target = to.join(entry.file_name());
            if meta.is_dir() {
                pending.push((entry.path(), target));
            } else {
                fs::copy(entry.path(), &target)
                    .with_context(|| format!("Copying {}", entry.path().display()))?;
                total.files = total.files.saturating_add(1);
                total.bytes = total.bytes.saturating_add(meta.len());
            }
        }
    }
    Ok(total)
}

fn forbidden_mod_file(relative: &Path) -> bool {
    let Some(name) = relative.file_name().and_then(|n| n.to_str()) else {
        return true;
    };
    let loaded = name
        .rsplit_once('.')
        .filter(|(_, suffix)| {
            suffix.eq_ignore_ascii_case("off") || suffix.eq_ignore_ascii_case("disabled")
        })
        .map_or(name, |(base, _)| base);
    crate::mods::runtime_file(loaded)
        || relative.components().any(|part| {
            part.as_os_str()
                .to_str()
                .is_some_and(crate::mods::runtime_folder)
        })
}

fn merge_mods(source: &Path, dest: &Path, warnings: &mut Vec<String>) -> Result<FileStats> {
    ensure!(
        plain_dir(source),
        "Expected a regular mods directory: {}",
        source.display()
    );
    fs::create_dir_all(dest)?;
    let mut total = FileStats::default();
    let mut pending = vec![(source.to_owned(), dest.to_owned(), PathBuf::new())];
    while let Some((from, to, relative)) = pending.pop() {
        for entry in fs::read_dir(&from)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            ensure!(
                !linked(&meta) && (meta.is_file() || meta.is_dir()),
                "Linked or special files cannot be migrated: {}",
                entry.path().display()
            );
            let rel = relative.join(entry.file_name());
            if forbidden_mod_file(&rel) {
                warnings.push(format!("Skipped reserved runtime file: {}", rel.display()));
                continue;
            }
            let target = to.join(entry.file_name());
            if meta.is_dir() {
                fs::create_dir_all(&target)?;
                pending.push((entry.path(), target, rel));
            } else {
                fs::copy(entry.path(), &target)
                    .with_context(|| format!("Copying {}", entry.path().display()))?;
                total.files = total.files.saturating_add(1);
                total.bytes = total.bytes.saturating_add(meta.len());
            }
        }
    }
    Ok(total)
}

fn safe_vise_dir(value: &str) -> Option<PathBuf> {
    let value = value.trim();
    if value.is_empty() || value.starts_with(['/', '\\']) || value.contains(':') {
        return None;
    }
    let mut out = PathBuf::new();
    for part in value
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
    {
        if part == ".."
            || part.eq_ignore_ascii_case(".disabled")
            || matches!(
                part.to_ascii_lowercase().as_str(),
                "windows" | "system32" | "syswow64" | "winsxs" | "d3d12" | "shader-replace"
            )
        {
            return None;
        }
        out.push(part);
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn vise_sources(runtime: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut found = Vec::new();
    let ini = runtime.join("vise.ini");
    if plain_file(&ini) {
        found.push((PathBuf::from("vise.ini"), ini.clone()));
    }
    let mut dirs = vec![PathBuf::from("plugins"), PathBuf::from("scripts")];
    if let Ok(text) = fs::read_to_string(&ini) {
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.split([';', '#']).next().unwrap_or_default().trim();
            if line.starts_with('[') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if matches!(
                key.trim().to_ascii_lowercase().as_str(),
                "plugins_dir" | "scripts_dir"
            ) && let Some(dir) = safe_vise_dir(value)
            {
                dirs.push(dir);
            }
        }
    }
    dirs.sort();
    dirs.dedup();
    for rel in dirs {
        let path = runtime.join(&rel);
        if plain_dir(&path) {
            found.push((rel, path));
        }
    }
    found
}

fn normalize_candidate(path: &Path) -> PathBuf {
    let mut dir = if path.is_file() {
        path.parent().unwrap_or(path).to_owned()
    } else {
        path.to_owned()
    };
    loop {
        let parent = dir.parent();
        if name_is(&dir, "data")
            || name_is(&dir, "cache")
            || name_is(&dir, "mods")
            || name_is(&dir, "ultrawide")
        {
            if let Some(parent) = parent {
                dir = parent.to_owned();
                continue;
            }
        }
        if name_is(&dir, "shaders") && parent.is_some_and(|p| name_is(p, "cache")) {
            dir = parent.and_then(Path::parent).unwrap_or(&dir).to_owned();
            continue;
        }
        if name_is(&dir, "saves") && parent.is_some_and(|p| name_is(p, TITLE)) {
            dir = parent
                .and_then(Path::parent)
                .and_then(Path::parent)
                .unwrap_or(&dir)
                .to_owned();
            continue;
        }
        if name_is(&dir, TITLE) && parent.is_some_and(|p| name_is(p, "data")) {
            dir = parent.and_then(Path::parent).unwrap_or(&dir).to_owned();
            continue;
        }
        break;
    }
    dir
}

fn folder_hint(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|n| {
            let n = n.to_ascii_lowercase();
            ["vodka", "larp", "larpcity", "victory", "revictory", "cnf"]
                .iter()
                .any(|word| n.contains(word))
        })
        .unwrap_or(false)
}

fn add_appdata_candidates(base: &Path, candidates: &mut Vec<(PathBuf, Origin)>) {
    for name in ["larp", "vodka", "VODKA", "LarpCity", "app.skuza.vodka"] {
        let dir = base.join(name);
        if plain_dir(&dir) {
            candidates.push((dir, Origin::AppData));
        }
    }
    for entry in fs::read_dir(base).into_iter().flatten().flatten().take(256) {
        if !entry.file_type().is_ok_and(|t| t.is_dir()) || !folder_hint(&entry.path()) {
            continue;
        }
        candidates.push((entry.path(), Origin::AppData));
        for sub in fs::read_dir(entry.path())
            .into_iter()
            .flatten()
            .flatten()
            .take(64)
        {
            if sub.file_type().is_ok_and(|t| t.is_dir()) {
                candidates.push((sub.path(), Origin::AppData));
            }
        }
    }
}

fn add_siblings(exe_dir: &Path, candidates: &mut Vec<(PathBuf, Origin)>) {
    let Some(parent) = exe_dir.parent() else {
        return;
    };
    if !same_path(parent, exe_dir) {
        candidates.push((parent.to_owned(), Origin::Parent));
    }
    for entry in fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .take(256)
    {
        let path = entry.path();
        if same_path(&path, exe_dir) || !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let executable = ["vodka.exe", "vodka-launcher.exe", "larp.exe", "victory.exe"]
            .iter()
            .any(|name| plain_file(&path.join(name)));
        if executable || folder_hint(&path) {
            candidates.push((path, Origin::Sibling));
        }
    }
}

pub(crate) fn detect(ctx: &ScanContext, extra: Option<&Path>) -> Vec<LegacyInstall> {
    let mut candidates = Vec::new();
    if let Some(extra) = extra.filter(|p| !p.as_os_str().is_empty()) {
        candidates.push((normalize_candidate(extra), Origin::Manual));
    }
    if let Some(local) = &ctx.local_app_data {
        add_appdata_candidates(local, &mut candidates);
    }
    if let Some(roaming) = &ctx.roaming_app_data {
        add_appdata_candidates(roaming, &mut candidates);
    }
    if let Some(exe_dir) = ctx.current_exe.parent() {
        add_siblings(exe_dir, &mut candidates);
        if name_is(exe_dir, "bin")
            && let Some(grandparent) = exe_dir.parent()
        {
            add_siblings(grandparent, &mut candidates);
        }
    }

    let mut seen = HashSet::new();
    let mut installs = Vec::new();
    for (candidate, origin) in candidates {
        let root = normalize_candidate(&candidate);
        if !seen.insert(path_key(&root)) {
            continue;
        }
        let Some(layout) = inspect(&root, origin) else {
            continue;
        };
        if active_install(ctx, &layout) {
            continue;
        }
        installs.push(layout.install);
    }
    installs.sort_by(|a, b| {
        b.chosen
            .cmp(&a.chosen)
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| path_key(&a.root).cmp(&path_key(&b.root)))
    });
    installs
}

fn active_install(ctx: &ScanContext, layout: &Layout) -> bool {
    let root = &layout.install.root;
    let canonical_launcher = |name: &str| {
        root.join(name)
            .canonicalize()
            .is_ok_and(|exe| same_path(&exe, &ctx.current_exe))
    };
    if same_path(root, &ctx.base)
        || ctx
            .current_exe
            .parent()
            .is_some_and(|dir| same_path(root, dir))
        || canonical_launcher("razka-launcher.exe")
        || canonical_launcher("vodka-launcher.exe")
    {
        return true;
    }
    // RAZKA and LarpCity historically share LOCALAPPDATA/larp. Do not offer
    // the active data/cache directories back as a source to overwrite themselves.
    layout.launcher_config.is_none()
        && layout.runtime_exe.is_none()
        && same_path(&layout.data_dir, &ctx.data_dir)
        && same_path(&layout.cache_dir, &ctx.cache_dir)
}

fn inspect(path: &Path, origin: Origin) -> Option<Layout> {
    // Discovery never resolves a selected link or traverses a linked ancestor.
    for ancestor in path.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(meta) if linked(&meta) => return None,
            Ok(_) => (),
            Err(_) => break,
        }
    }
    let root = normalize_candidate(path);
    if !plain_dir(&root) {
        return None;
    }
    let root = fs::canonicalize(&root).ok()?;
    let launcher_config = first_file([
        root.join("launcher-config.json"),
        root.join("launcher-settings.json"),
    ]);
    let saved = launcher_config
        .as_deref()
        .and_then(crate::config::read_legacy_paths)
        .unwrap_or_default();
    let saved_dir = |path: &Path| {
        (!path.as_os_str().is_empty() && path.is_absolute() && plain_dir(path))
            .then(|| path.to_owned())
    };
    let saved_file = |path: &Path| {
        (!path.as_os_str().is_empty() && path.is_absolute() && plain_file(path))
            .then(|| path.to_owned())
    };

    let launcher_exe = first_file([
        root.join("vodka-launcher.exe"),
        root.join("larp-launcher.exe"),
        root.join("bin/vodka-launcher.exe"),
        root.join("bin/larp-launcher.exe"),
    ]);
    let runtime_exe = first_file([
        root.join("vodka.exe"),
        root.join("larp.exe"),
        root.join("victory.exe"),
        root.join("revictory.exe"),
        root.join("cnf-larp.exe"),
        root.join("bin/vodka.exe"),
        root.join("bin/larp.exe"),
        root.join("bin/victory.exe"),
    ]);
    let runtime_dir = runtime_exe
        .as_deref()
        .and_then(Path::parent)
        .unwrap_or(&root)
        .to_owned();
    let data_dir = saved_dir(&saved.data_dir)
        .or_else(|| first_dir([root.join("data"), root.join("larp/data")]))
        .unwrap_or_else(|| root.join("data"));
    let cache_dir = saved_dir(&saved.cache_dir)
        .or_else(|| first_dir([root.join("cache"), root.join("larp/cache")]))
        .unwrap_or_else(|| root.join("cache"));
    let mods_dir = saved_dir(&saved.mods_dir)
        .or_else(|| first_dir([root.join("mods"), runtime_dir.join("mods")]))
        .unwrap_or_else(|| root.join("mods"));
    let saves_dir = data_dir.join(TITLE).join("saves");
    let shaders_dir = cache_dir.join("shaders");
    let settings = first_file([
        data_dir.join(TITLE).join("settings.ini"),
        root.join(TITLE).join("settings.ini"),
        root.join("settings.ini"),
        data_dir.join("settings.ini"),
    ]);
    let bindings = saved_file(&saved.bindings).or_else(|| {
        first_file([
            root.join("bindings.ini"),
            runtime_dir.join("bindings.ini"),
            data_dir.join("bindings.ini"),
            saved.game_dir.join("bindings.ini"),
        ])
    });
    let ultrawide = first_file([
        runtime_dir.join("ultrawide/uw-options.ini"),
        root.join("ultrawide/uw-options.ini"),
    ]);
    let portable_marker = first_file([
        root.join("vodka-portable.txt"),
        root.join("razka-portable.txt"),
    ]);
    let vise = vise_sources(&runtime_dir);

    let has_saves = plain_dir(&saves_dir) && tree_stats(&saves_dir).files > 0;
    let has_cache = plain_dir(&shaders_dir) && tree_stats(&shaders_dir).files > 0;
    let has_mods = plain_dir(&mods_dir) && tree_stats(&mods_dir).files > 0;
    let strong = runtime_exe.is_some()
        || launcher_exe.is_some()
        || launcher_config.is_some()
        || settings.is_some()
        || has_saves
        || has_cache
        || portable_marker.is_some();
    let anything =
        strong || bindings.is_some() || ultrawide.is_some() || has_mods || !vise.is_empty();
    if !anything || (origin != Origin::Manual && !strong && !folder_hint(&root)) {
        return None;
    }

    let lower_name = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let victory = lower_name.contains("victory")
        || lower_name.contains("cnf")
        || runtime_exe.as_deref().is_some_and(|exe| {
            exe.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.eq_ignore_ascii_case("victory.exe")
                    || n.eq_ignore_ascii_case("revictory.exe")
                    || n.eq_ignore_ascii_case("cnf-larp.exe")
            })
        })
        || plain_file(&root.join("shader-replace/.shader-pack-version"));
    let vodka_exe = first_file([root.join("vodka.exe"), root.join("bin/vodka.exe")]);
    let vodka = !victory
        && (vodka_exe.is_some()
            || launcher_exe.as_deref().is_some_and(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("vodka-launcher.exe"))
            })
            || lower_name.contains("vodka"));
    let (family, family_name) = if victory {
        (Family::CnfVictory, "cnf-victory")
    } else if vodka {
        (Family::Vodka, "vodka")
    } else {
        (Family::LarpCity, "larpcity")
    };
    let portable = portable_marker.is_some()
        || (family == Family::Vodka
            && (vodka_exe.is_some() || launcher_exe.is_some())
            && (plain_dir(&root.join("data"))
                || plain_dir(&root.join("cache"))
                || launcher_config.is_some()));
    let kind = match (family, portable, origin) {
        (Family::Vodka, true, _) => "VODKA Portable",
        (Family::Vodka, false, Origin::AppData) => "VODKA AppData",
        (Family::Vodka, false, _) => "VODKA",
        (Family::LarpCity, _, Origin::AppData) => "LarpCity (AppData)",
        (Family::LarpCity, _, _) => "LarpCity",
        (Family::CnfVictory, _, _) => "CNF / VIctory",
    }
    .to_owned();
    let can_replace = family == Family::Vodka
        && portable
        && origin != Origin::AppData
        && plain_file(&root.join("vodka.exe"));

    let mut configs = FileStats::default();
    for file in [
        settings.as_deref(),
        bindings.as_deref(),
        ultrawide.as_deref(),
        launcher_config.as_deref(),
        portable_marker.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        configs.add(file_stats(file));
    }
    let mut mods = if has_mods {
        tree_stats(&mods_dir)
    } else {
        FileStats::default()
    };
    for (_, source) in &vise {
        let stat = if source.is_dir() {
            tree_stats(source)
        } else {
            file_stats(source)
        };
        mods.add(stat);
    }
    let version = read_version(&root, runtime_exe.as_deref(), launcher_exe.as_deref());
    Some(Layout {
        install: LegacyInstall {
            id: root.to_string_lossy().into_owned(),
            root: root.clone(),
            kind,
            family: family_name.into(),
            version,
            portable,
            can_replace,
            chosen: origin == Origin::Manual,
            configs,
            saves: if has_saves {
                tree_stats(&saves_dir)
            } else {
                FileStats::default()
            },
            shader_cache: if has_cache {
                tree_stats(&shaders_dir)
            } else {
                FileStats::default()
            },
            mods,
        },
        data_dir,
        cache_dir,
        mods_dir,
        runtime_exe,
        settings,
        bindings,
        ultrawide,
        launcher_config,
        portable_marker,
        saves_dir,
        shaders_dir,
        vise,
    })
}

fn clean_version(text: &str) -> Option<String> {
    let value = text
        .trim_matches(|c: char| c.is_whitespace() || c == '\0' || c == 'v')
        .chars()
        .take(48)
        .collect::<String>();
    (!value.is_empty()
        && value.chars().any(|c| c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+')))
    .then_some(value)
}

fn utf16_version(bytes: &[u8], property: &str) -> Option<String> {
    let needle: Vec<u8> = property.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let start = bytes.windows(needle.len()).position(|w| w == needle)? + needle.len();
    let mut cursor = start;
    while cursor + 1 < bytes.len() && bytes[cursor] == 0 && bytes[cursor + 1] == 0 {
        cursor += 2;
    }
    let mut text = String::new();
    while cursor + 1 < bytes.len() && text.len() < 48 {
        let ch = u16::from_le_bytes([bytes[cursor], bytes[cursor + 1]]);
        cursor += 2;
        if ch == 0 {
            break;
        }
        let ch = char::from_u32(u32::from(ch))?;
        if !(ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | '+')) {
            return None;
        }
        text.push(ch);
    }
    clean_version(&text).filter(|v| v.contains('.'))
}

fn binary_version(path: &Path) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len == 0 || len > 512 * 1024 * 1024 {
        return None;
    }
    let mut bytes = Vec::new();
    if len <= 64 * 1024 * 1024 {
        file.read_to_end(&mut bytes).ok()?;
    } else {
        let mut head = vec![0; 2 * 1024 * 1024];
        file.read_exact(&mut head).ok()?;
        file.seek(SeekFrom::End(-32 * 1024 * 1024)).ok()?;
        file.read_to_end(&mut bytes).ok()?;
        head.extend(bytes);
        bytes = head;
    }
    for prefix in [b"VODKA-Launcher/".as_slice(), b"RAZKA-Launcher/".as_slice()] {
        if let Some(pos) = bytes.windows(prefix.len()).position(|w| w == prefix) {
            let rest = &bytes[pos + prefix.len()..];
            let end = rest
                .iter()
                .position(|b| {
                    !b.is_ascii_digit() && *b != b'.' && *b != b'-' && !b.is_ascii_alphabetic()
                })
                .unwrap_or(rest.len());
            if let Some(version) = std::str::from_utf8(&rest[..end])
                .ok()
                .and_then(clean_version)
            {
                return Some(version);
            }
        }
    }
    utf16_version(&bytes, "FileVersion").or_else(|| utf16_version(&bytes, "ProductVersion"))
}

fn read_version(root: &Path, runtime: Option<&Path>, launcher: Option<&Path>) -> Option<String> {
    for file in [
        root.join("version.txt"),
        root.join("VERSION"),
        root.join("shader-replace/.shader-pack-version"),
    ] {
        if plain_file(&file)
            && let Ok(text) = fs::read_to_string(file)
            && let Some(version) = clean_version(text.lines().next().unwrap_or_default())
        {
            return Some(version);
        }
    }
    launcher
        .and_then(binary_version)
        .or_else(|| runtime.and_then(binary_version))
}

/// Adapt only active INI assignments. Comments, sections, FOV, mouse values,
/// post-processing and all unrelated bytes retain their spelling and spacing.
pub(crate) fn adapt_amd_settings(input: &str) -> (String, Vec<String>) {
    adapt_settings(input, true)
}

fn adapt_settings(input: &str, amd_defaults: bool) -> (String, Vec<String>) {
    let (bom, source) = input
        .strip_prefix('\u{feff}')
        .map_or(("", input), |source| ("\u{feff}", source));
    let newline = if source.contains("\r\n") || source.is_empty() {
        "\r\n"
    } else {
        "\n"
    };
    let mut output = String::with_capacity(source.len() + 96);
    let mut seen = HashSet::new();
    let mut adjustments = Vec::new();
    for raw in source.split_inclusive('\n') {
        let (line, ending) = raw.strip_suffix("\r\n").map_or_else(
            || raw.strip_suffix('\n').map_or((raw, ""), |l| (l, "\n")),
            |l| (l, "\r\n"),
        );
        let trimmed = line.trim_start();
        let Some(eq) = line.find('=') else {
            output.push_str(raw);
            continue;
        };
        if trimmed.starts_with([';', '#', '[']) {
            output.push_str(raw);
            continue;
        }
        let key = line[..eq].trim().to_ascii_lowercase();
        if key.is_empty() {
            output.push_str(raw);
            continue;
        }
        seen.insert(key.clone());
        let after = &line[eq + 1..];
        let leading = after.len() - after.trim_start().len();
        let rest = &after[leading..];
        let comment = rest.find([';', '#']).unwrap_or(rest.len());
        let value_len = rest[..comment].trim_end().len();
        let value = rest[..value_len].trim();
        if matches!(key.as_str(), "reflex" | "ray_reconstruction" | "frame_warp") {
            let note = format!("{key}: removed (retired)");
            if !adjustments.contains(&note) {
                adjustments.push(note);
            }
            continue;
        }
        let lower = value.to_ascii_lowercase();
        let replacement = match key.as_str() {
            "upscaler" if matches!(lower.as_str(), "dlss" | "xess") => {
                Some(("auto", format!("upscaler: {lower} → auto")))
            }
            "frame_generator" if matches!(lower.as_str(), "dlss" | "xess" | "xefg") => {
                Some(("auto", format!("frame_generator: {lower} → auto")))
            }
            "frame_generation" => lower
                .strip_suffix('x')
                .unwrap_or(&lower)
                .parse::<u8>()
                .ok()
                .and_then(|rate| match rate {
                    0 if lower != "off" => Some(("off", "frame_generation: 0 → off".to_owned())),
                    1..=8 if lower != "2x" => {
                        Some(("2x", format!("frame_generation: {lower} → 2x")))
                    }
                    _ => None,
                }),
            _ => None,
        };
        if let Some((new, note)) = replacement {
            let start = eq + 1 + leading;
            output.push_str(&line[..start]);
            output.push_str(new);
            output.push_str(&line[start + value_len..]);
            output.push_str(ending);
            if !adjustments.contains(&note) {
                adjustments.push(note);
            }
        } else {
            output.push_str(raw);
        }
    }
    let defaults = [
        (
            "rebar_zero_copy",
            "auto",
            "rebar_zero_copy: → auto (added for RAZKA)",
        ),
        (
            "rt_mode",
            "hybrid_quarter",
            "rt_mode: → hybrid_quarter (added; runtime support pending)",
        ),
    ];
    let missing: Vec<_> = defaults
        .into_iter()
        .filter(|(key, _, _)| amd_defaults && !seen.contains(*key))
        .collect();
    if !missing.is_empty() {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push_str(newline);
        }
        if !output.is_empty() && !output.ends_with(&format!("{newline}{newline}")) {
            output.push_str(newline);
        }
        output.push_str("[razka]");
        output.push_str(newline);
        for (key, value, note) in missing {
            output.push_str(&format!("{key} = {value}{newline}"));
            adjustments.push(note.to_owned());
        }
    }
    (format!("{bom}{output}"), adjustments)
}

#[derive(Debug)]
struct Target {
    base: PathBuf,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    bindings: PathBuf,
    ultrawide: PathBuf,
    mods_dir: PathBuf,
    runtime_dir: PathBuf,
}

impl Target {
    fn resolve(ctx: &MigrateContext, layout: &Layout, replace: bool) -> Result<Self> {
        let current = &ctx.config.paths;
        let current_runtime = current
            .larp_exe
            .parent()
            .or_else(|| ctx.scan.current_exe.parent())
            .unwrap_or(&ctx.scan.base)
            .to_owned();
        let target = if replace {
            // Conversion to a portable RAZKA install deliberately rebinds any
            // old external data/cache/bindings paths into the portable root.
            Self {
                base: layout.install.root.clone(),
                data_dir: layout.install.root.join("data"),
                cache_dir: layout.install.root.join("cache"),
                bindings: layout.install.root.join("bindings.ini"),
                ultrawide: layout.install.root.join("ultrawide/uw-options.ini"),
                mods_dir: layout.install.root.join("mods"),
                runtime_dir: layout.install.root.clone(),
            }
        } else {
            ensure!(
                !current.data_dir.as_os_str().is_empty(),
                "Choose the RAZKA data folder first"
            );
            ensure!(
                !current.cache_dir.as_os_str().is_empty(),
                "Choose the RAZKA cache folder first"
            );
            Self {
                base: ctx.scan.base.clone(),
                data_dir: current.data_dir.clone(),
                cache_dir: current.cache_dir.clone(),
                bindings: bindings::resolve_path(
                    &current.bindings,
                    &current.game_dir,
                    &ctx.scan.base,
                ),
                ultrawide: current_runtime.join("ultrawide/uw-options.ini"),
                mods_dir: if current.mods_dir.as_os_str().is_empty() {
                    ctx.scan.mods_dir.clone()
                } else {
                    current.mods_dir.clone()
                },
                runtime_dir: current_runtime,
            }
        };
        for path in [
            &target.base,
            &target.data_dir,
            &target.cache_dir,
            &target.bindings,
            &target.ultrawide,
            &target.mods_dir,
            &target.runtime_dir,
        ] {
            ensure_no_linked_ancestors(path, false)?;
        }
        ensure!(
            target
                .bindings
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ini")),
            "The bindings destination must be an .ini file"
        );
        let default_mods = target.runtime_dir.join("mods");
        if !same_path(&target.mods_dir, &default_mods) {
            for reserved in [&target.runtime_dir, &target.data_dir, &target.cache_dir] {
                ensure!(
                    !inside(&target.mods_dir, reserved) && !inside(reserved, &target.mods_dir),
                    "Choose a dedicated mods folder separate from runtime, data and launcher files"
                );
            }
            ensure!(
                !same_path(&target.mods_dir, &target.base)
                    && !inside(&target.base, &target.mods_dir),
                "The mods folder cannot contain the launcher configuration"
            );
        }
        Ok(target)
    }

    fn settings(&self) -> PathBuf {
        settings::path(&self.data_dir)
    }

    fn saves(&self) -> PathBuf {
        self.data_dir.join(TITLE).join("saves")
    }

    fn shaders(&self) -> PathBuf {
        self.cache_dir.join("shaders")
    }

    fn imported_paths(&self, options: &MigrationOptions, replace: bool) -> ImportedPaths {
        ImportedPaths {
            data_dir: (replace || options.configs || options.saves).then(|| self.data_dir.clone()),
            cache_dir: (replace || options.shader_cache).then(|| self.cache_dir.clone()),
            bindings: (replace || options.configs).then(|| self.bindings.clone()),
            mods_dir: (replace || options.mods).then(|| self.mods_dir.clone()),
            install_dir: replace.then(|| self.base.clone()),
        }
    }
}

struct Backups {
    root: PathBuf,
    entries: Vec<(PathBuf, PathBuf)>,
    seen: HashSet<String>,
}

impl Backups {
    fn create(base: &Path, now: SystemTime) -> Result<Self> {
        let root = base.join("backups");
        ensure_no_linked_ancestors(&root, false)?;
        fs::create_dir_all(&root)?;
        let stamp = timestamp(now);
        for attempt in 0..100 {
            let name = if attempt == 0 {
                format!("pre-migration-{stamp}")
            } else {
                format!("pre-migration-{stamp}-{attempt:02}")
            };
            let path = root.join(name);
            match fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Self {
                        root: path,
                        entries: Vec::new(),
                        seen: HashSet::new(),
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e).context("Creating the pre-migration backup"),
            }
        }
        bail!("Could not allocate a unique pre-migration backup folder")
    }

    fn copy(&mut self, source: &Path, name: &str) -> Result<FileStats> {
        if source.as_os_str().is_empty()
            || fs::symlink_metadata(source).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
            || !self.seen.insert(path_key(source))
        {
            return Ok(FileStats::default());
        }
        ensure_no_linked_ancestors(source, false)?;
        let dest = self.root.join(name);
        ensure!(
            !dest.try_exists()?,
            "Backup entry already exists: {}",
            dest.display()
        );
        let stats = if plain_dir(source) {
            copy_tree_new(source, &dest)
        } else {
            copy_file(source, &dest)
        }
        .with_context(|| format!("Backing up {}", source.display()))?;
        self.entries.push((source.to_owned(), dest));
        Ok(stats)
    }

    fn link_note(&mut self, link: &Path, name: &str) -> Result<()> {
        if !self.seen.insert(path_key(link)) {
            return Ok(());
        }
        let target = fs::read_link(link)?;
        let dest = self.root.join(name);
        fs::write(&dest, target.to_string_lossy().as_bytes())?;
        self.entries.push((link.to_owned(), dest));
        Ok(())
    }

    fn write_manifest(&self, source: &Path, stamp: SystemTime) -> Result<()> {
        let mut text = format!(
            "RAZKA pre-migration backup\r\nCreated (UTC): {}\r\nSource: {}\r\n\r\n",
            timestamp(stamp),
            source.display()
        );
        for (original, copy) in &self.entries {
            text.push_str(&format!("{}\t{}\r\n", original.display(), copy.display()));
        }
        fs::write(self.root.join("manifest.txt"), text).context("Writing the backup manifest")
    }
}

fn timestamp(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs() as i64);
    let days = seconds.div_euclid(86_400);
    let day_seconds = seconds.rem_euclid(86_400);
    // Howard Hinnant's civil_from_days, with the Unix epoch at 1970-01-01.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}-{:02}-{:02}-{:02}",
        day_seconds / 3600,
        day_seconds % 3600 / 60,
        day_seconds % 60
    )
}

static NEXT_WORKSPACE: AtomicU64 = AtomicU64::new(0);

fn workspace(parent: &Path) -> Result<PathBuf> {
    fs::create_dir_all(parent)?;
    for _ in 0..100 {
        let serial = NEXT_WORKSPACE.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".razka-migration-{}-{serial}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).context("Creating migration staging"),
        }
    }
    bail!(
        "Could not allocate migration staging in {}",
        parent.display()
    )
}

#[derive(Debug)]
struct Change {
    dest: PathBuf,
    staged: Option<PathBuf>,
    trash: PathBuf,
    archive: Option<PathBuf>,
    allow_linked_leaf: bool,
    displaced: bool,
    archived: bool,
    installed: bool,
}

impl Change {
    fn apply(&mut self) -> Result<()> {
        match fs::symlink_metadata(&self.dest) {
            Ok(meta) => {
                ensure!(
                    !linked(&meta) || self.allow_linked_leaf,
                    "Refusing to displace linked path {}",
                    self.dest.display()
                );
                fs::rename(&self.dest, &self.trash)
                    .with_context(|| format!("Moving aside {}", self.dest.display()))?;
                self.displaced = true;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e).with_context(|| format!("Checking {}", self.dest.display())),
        }
        if let Some(archive) = &self.archive {
            if self.displaced {
                fs::create_dir_all(archive.parent().context("Archive has no parent")?)?;
                ensure!(
                    !archive.try_exists()?,
                    "Legacy archive already exists: {}",
                    archive.display()
                );
                fs::rename(&self.trash, archive)
                    .with_context(|| format!("Archiving into {}", archive.display()))?;
                self.archived = true;
            }
        }
        if let Some(staged) = &self.staged {
            fs::rename(staged, &self.dest)
                .with_context(|| format!("Installing {}", self.dest.display()))?;
            self.installed = true;
        }
        Ok(())
    }

    fn rollback(&mut self) -> Result<()> {
        if self.installed {
            remove_any(&self.dest)?;
            self.installed = false;
        }
        if self.archived {
            let archive = self.archive.as_ref().context("Missing archive path")?;
            fs::rename(archive, &self.dest)?;
            self.archived = false;
            self.displaced = false;
        } else if self.displaced {
            fs::rename(&self.trash, &self.dest)?;
            self.displaced = false;
        }
        Ok(())
    }
}

fn remove_any(path: &Path) -> Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if linked(&meta) {
        #[cfg(windows)]
        if fs::remove_dir(path).is_ok() {
            return Ok(());
        }
        fs::remove_file(path)?;
    } else if meta.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[derive(Default)]
struct Plan {
    changes: Vec<Change>,
    workspaces: Vec<PathBuf>,
}

impl Plan {
    fn reserve(&mut self, dest: &Path, allow_linked_leaf: bool) -> Result<PathBuf> {
        ensure_no_linked_ancestors(dest, allow_linked_leaf)?;
        ensure!(
            !self.changes.iter().any(|c| same_path(&c.dest, dest)),
            "Two migration steps target {}",
            dest.display()
        );
        let parent = dest
            .parent()
            .context("Destination has no parent")?
            .to_owned();
        let workspace = workspace(&parent)?;
        self.workspaces.push(workspace.clone());
        let trash = workspace.join("original");
        self.changes.push(Change {
            dest: dest.to_owned(),
            staged: None,
            trash,
            archive: None,
            allow_linked_leaf,
            displaced: false,
            archived: false,
            installed: false,
        });
        Ok(workspace.join("payload"))
    }

    fn stage_bytes(&mut self, dest: &Path, bytes: &[u8]) -> Result<()> {
        let staged = self.reserve(dest, false)?;
        fs::write(&staged, bytes)?;
        self.changes.last_mut().context("Missing change")?.staged = Some(staged);
        Ok(())
    }

    fn stage_file(&mut self, source: &Path, dest: &Path) -> Result<FileStats> {
        let staged = self.reserve(dest, false)?;
        let stats = copy_file(source, &staged)?;
        self.changes.last_mut().context("Missing change")?.staged = Some(staged);
        Ok(stats)
    }

    fn stage_tree(&mut self, source: &Path, dest: &Path) -> Result<FileStats> {
        let staged = self.reserve(dest, false)?;
        let stats = copy_tree_new(source, &staged)?;
        self.changes.last_mut().context("Missing change")?.staged = Some(staged);
        Ok(stats)
    }

    fn stage_allowlisted_tree(
        &mut self,
        source: &Path,
        dest: &Path,
        folder: &str,
        warnings: &mut Vec<String>,
    ) -> Result<FileStats> {
        ensure!(
            plain_dir(source),
            "Expected a regular directory: {}",
            source.display()
        );
        let mut selected = Vec::new();
        if folder == "shader-replace" {
            let mut skipped = 0_u64;
            for entry in fs::read_dir(source)? {
                let entry = entry?;
                let meta = entry.metadata()?;
                ensure!(
                    !linked(&meta),
                    "Linked shader files cannot be deployed: {}",
                    entry.path().display()
                );
                let name = entry.file_name();
                let text = name.to_string_lossy();
                if meta.is_file() && crate::pcsetup::release_shader_name(&text) {
                    selected.push((entry.path(), PathBuf::from(name)));
                } else {
                    skipped += 1;
                }
            }
            if skipped > 0 {
                warnings.push(format!(
                    "Left {skipped} non-release shader-pack entr{} out of the replacement.",
                    if skipped == 1 { "y" } else { "ies" }
                ));
            }
        } else {
            for relative in companion_manifest(folder) {
                let path = source.join(relative);
                match fs::symlink_metadata(&path) {
                    Ok(meta) => {
                        ensure!(
                            meta.is_file() && !linked(&meta),
                            "Expected a regular RAZKA companion file: {}",
                            path.display()
                        );
                        selected.push((path, PathBuf::from(relative)));
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                    Err(e) => {
                        return Err(e).with_context(|| format!("Checking {}", path.display()));
                    }
                }
            }
        }
        if selected.is_empty() {
            return Ok(FileStats::default());
        }
        let staged = self.reserve(dest, false)?;
        fs::create_dir(&staged)?;
        let mut total = FileStats::default();
        for (from, relative) in selected {
            total.add(copy_file(&from, &staged.join(relative))?);
        }
        self.changes.last_mut().context("Missing change")?.staged = Some(staged);
        Ok(total)
    }

    fn stage_merged_mods(
        &mut self,
        source: &Path,
        dest: &Path,
        warnings: &mut Vec<String>,
    ) -> Result<FileStats> {
        let staged = self.reserve(dest, false)?;
        if plain_dir(dest) {
            copy_tree_new(dest, &staged)?;
        } else {
            fs::create_dir(&staged)?;
        }
        let stats = merge_mods(source, &staged, warnings)?;
        self.changes.last_mut().context("Missing change")?.staged = Some(staged);
        Ok(stats)
    }

    fn stage_saves(&mut self, source: &Path, target: &Target) -> Result<u64> {
        let staged = self.reserve(&target.saves(), false)?;
        let copied = copy_validated_saves(source, &target.data_dir, &staged)?;
        self.changes.last_mut().context("Missing change")?.staged = Some(staged);
        Ok(copied)
    }

    fn stage_cache_link(&mut self, source: &Path, dest: &Path) -> Result<()> {
        let staged = self.reserve(dest, true)?;
        let target = fs::canonicalize(source)?;
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(&target, &staged).context(
            "Creating a directory symbolic link requires Developer Mode or administrator approval; choose Copy cache instead",
        )?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &staged)?;
        #[cfg(not(any(windows, unix)))]
        bail!("Linked shader caches are not supported on this platform");
        self.changes.last_mut().context("Missing change")?.staged = Some(staged);
        Ok(())
    }

    fn archive_into(&mut self, dest: &Path, archive: PathBuf) -> Result<()> {
        ensure_no_linked_ancestors(&archive, false)?;
        ensure!(
            !archive.try_exists()?,
            "Legacy archive already exists: {}",
            archive.display()
        );
        let index = self
            .changes
            .iter()
            .position(|c| same_path(&c.dest, dest))
            .context("Missing replacement change")?;
        self.changes[index].archive = Some(archive);
        Ok(())
    }

    fn move_to_archive(&mut self, source: &Path, archive: PathBuf) -> Result<()> {
        ensure_no_linked_ancestors(&archive, false)?;
        ensure!(
            !archive.try_exists()?,
            "Legacy archive already exists: {}",
            archive.display()
        );
        self.reserve(source, false)?;
        let last = self.changes.last_mut().context("Missing change")?;
        last.archive = Some(archive);
        Ok(())
    }

    fn commit(mut self) -> Result<()> {
        for index in 0..self.changes.len() {
            if let Err(error) = self.changes[index].apply() {
                let mut restore = Vec::new();
                for change in self.changes[..=index].iter_mut().rev() {
                    if let Err(error) = change.rollback() {
                        restore.push(format!("{error:#}"));
                    }
                }
                if restore.is_empty() {
                    return Err(error.context("Migration failed; all active files were restored"));
                }
                bail!(
                    "Migration failed ({error:#}). Rollback also reported: {}. Restore from the pre-migration backup.",
                    restore.join("; ")
                );
            }
        }
        Ok(())
    }
}

impl Drop for Plan {
    fn drop(&mut self) {
        for workspace in self.workspaces.iter().rev() {
            let _ = fs::remove_dir_all(workspace);
        }
    }
}

/// Exact companion filenames produced by scripts/get-runtimes.ps1 and the
/// release builder. User data or another fork's files are never inherited.
fn companion_manifest(folder: &str) -> &'static [&'static str] {
    match folder {
        "d3d12" => &["D3D12Core.dll", "LICENSE.txt", "LICENSE-CODE.txt"],
        "fsr" => &[
            "amd_fidelityfx_loader_dx12.dll",
            "amd_fidelityfx_upscaler_dx12.dll",
            "amd_fidelityfx_framegeneration_dx12.dll",
            "LICENSE.md",
        ],
        "linux" => &["setup.sh", "run.sh", "common.sh", "README.md"],
        "scripts" => &["get-runtimes.ps1"],
        "licenses" => &[
            "D3D12MA-LICENSE.txt",
            "D3D12MA-NOTICES.txt",
            "VI-Ultrawide-CREDITS.txt",
        ],
        _ => &[],
    }
}

fn archive_path(root: &Path, stamp: &str, name: &str) -> PathBuf {
    let dir = root.join("backups/legacy-launcher");
    let direct = dir.join(name);
    if !direct.exists() {
        return direct;
    }
    let dated = dir.join(stamp);
    if !dated.join(name).exists() {
        return dated.join(name);
    }
    for n in 1..1000 {
        let candidate = dated.join(format!("{n}-{name}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dated.join(format!(
        "{}-{name}",
        NEXT_WORKSPACE.fetch_add(1, Ordering::Relaxed)
    ))
}

fn decode_ini(bytes: &[u8]) -> Result<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        ensure!(
            rest.len() % 2 == 0,
            "Legacy settings.ini has a truncated UTF-16LE unit"
        );
        let words = std::iter::once(0xfeff).chain(
            rest.chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]])),
        );
        return char::decode_utf16(words)
            .collect::<std::result::Result<String, _>>()
            .context("Legacy settings.ini is not valid UTF-16LE");
    }
    String::from_utf8(bytes.to_owned()).context("Legacy settings.ini is not UTF-8")
}

fn adapt_settings_bytes(bytes: &[u8], amd: bool) -> Result<(Vec<u8>, Vec<String>)> {
    let utf16 = bytes.starts_with(&[0xff, 0xfe]);
    let original = decode_ini(bytes)?;
    // Retired provider settings are invalid on the AMD-only runtime regardless
    // of the currently detected adapter; only Radeon defaults depend on `amd`.
    let (adapted, changes) = adapt_settings(&original, amd);
    if !utf16 {
        return Ok((adapted.into_bytes(), changes));
    }
    let mut encoded = Vec::with_capacity(adapted.len() * 2);
    for unit in adapted.encode_utf16() {
        encoded.extend_from_slice(&unit.to_le_bytes());
    }
    Ok((encoded, changes))
}

fn rebound_current(ctx: &MigrateContext, paths: &ImportedPaths) -> Config {
    let mut next = ctx.config.clone();
    if let Some(dir) = &paths.install_dir {
        next.paths.larp_exe = dir.join("vodka.exe");
        next.paths.shader_replace = PathBuf::new();
    }
    if let Some(data) = &paths.data_dir {
        next.paths.data_dir = data.clone();
    }
    if let Some(cache) = &paths.cache_dir {
        next.paths.cache_dir = cache.clone();
    }
    if let Some(bindings) = &paths.bindings {
        next.paths.bindings = bindings.clone();
    }
    if let Some(mods) = &paths.mods_dir {
        let runtime = paths
            .install_dir
            .as_deref()
            .or_else(|| next.paths.larp_exe.parent());
        next.paths.mods_dir = if runtime.is_some_and(|dir| same_path(&dir.join("mods"), mods)) {
            PathBuf::new()
        } else {
            mods.clone()
        };
    }
    next
}

fn distinct_payload(source: &Path, dest: &Path, replace: bool) -> Result<bool> {
    if same_path(source, dest) {
        ensure!(
            replace,
            "{} is already the active RAZKA destination",
            source.display()
        );
        return Ok(false);
    }
    ensure!(
        !inside(source, dest) && !inside(dest, source),
        "Choose source and destination folders that do not contain one another: {} ↔ {}",
        source.display(),
        dest.display()
    );
    Ok(true)
}

pub(crate) fn migrate(ctx: &MigrateContext, options: &MigrationOptions) -> Result<MigrationReport> {
    migrate_at(ctx, options, SystemTime::now())
}

fn migrate_at(
    ctx: &MigrateContext,
    options: &MigrationOptions,
    now: SystemTime,
) -> Result<MigrationReport> {
    ensure!(
        options.configs
            || options.saves
            || options.shader_cache
            || options.mods
            || options.replace_launcher,
        "Select at least one item to import"
    );
    let layout = inspect(&options.source, Origin::Manual)
        .context("Choose a detected VODKA, LarpCity or CNF/VIctory installation")?;
    ensure!(
        !active_install(&ctx.scan, &layout) || options.replace_launcher,
        "This is already the active RAZKA installation"
    );
    if options.replace_launcher {
        ensure!(
            layout.install.can_replace,
            "Only a separate VODKA portable folder can be replaced in place"
        );
        ensure!(
            !inside(&ctx.scan.current_exe, &layout.install.root),
            "Exit the launcher in this folder and run RAZKA from its own folder before replacing it"
        );
        ensure!(
            plain_file(&ctx.scan.current_exe),
            "The running RAZKA launcher executable could not be read"
        );
        ensure!(
            plain_file(&ctx.config.paths.larp_exe)
                && !inside(&ctx.config.paths.larp_exe, &layout.install.root),
            "Select the current RAZKA vodka.exe outside the legacy folder before replacing it"
        );
    }
    let target = Target::resolve(ctx, &layout, options.replace_launcher)?;
    let imported_paths = target.imported_paths(options, options.replace_launcher);
    let mut adjustments = Vec::new();
    let mut warnings = Vec::new();
    let mut next_config = rebound_current(ctx, &imported_paths);
    if options.configs
        && let Some(file) = &layout.launcher_config
    {
        match fs::read(file)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| ctx.config.for_legacy_import(&bytes, &imported_paths, &mut adjustments))
        {
            Ok(config) => next_config = config,
            Err(error) => warnings.push(format!(
                "Launcher preferences were not imported ({error:#}); current launcher preferences were kept."
            )),
        }
    }
    next_config.validate()?;

    // Validate all selected inputs before creating the backup or staging.
    if options.configs {
        ensure!(
            layout.settings.is_some()
                || layout.bindings.is_some()
                || layout.ultrawide.is_some()
                || layout.launcher_config.is_some()
                || (options.replace_launcher && layout.portable_marker.is_some()),
            "This installation has no configuration files to import"
        );
    }
    if options.saves {
        ensure!(
            layout.install.saves.files > 0,
            "This installation has no game saves to import"
        );
    }
    if options.shader_cache {
        ensure!(
            layout.install.shader_cache.files > 0,
            "This installation has no compiled shader cache to import"
        );
    }
    if options.mods {
        ensure!(
            layout.install.mods.files > 0,
            "This installation has no mods or VISE files to import"
        );
    }

    let stamp = timestamp(now);
    let mut backups = Backups::create(&target.base, now)?;
    // Mandatory RAZKA safety set, even for a cache-only or mods-only import.
    backups.copy(&target.settings(), "settings.ini")?;
    backups.copy(&target.bindings, "bindings.ini")?;
    backups.copy(&target.ultrawide, "uw-options.ini")?;
    backups.copy(&target.saves(), "saves")?;
    let active_config = ctx.scan.base.join("launcher-config.json");
    let target_config = target.base.join("launcher-config.json");
    if options.replace_launcher && !same_path(&active_config, &target_config) {
        backups.copy(&active_config, "active-launcher-config.json")?;
    }
    backups.copy(&target_config, "launcher-config.json")?;
    backups.copy(
        &target.base.join("launcher-settings.json"),
        "launcher-settings.json",
    )?;
    backups.copy(
        &target.base.join("vodka-portable.txt"),
        "vodka-portable.txt",
    )?;
    backups.copy(
        &target.base.join("razka-portable.txt"),
        "razka-portable.txt",
    )?;

    let dest_shaders = target.shaders();
    if options.shader_cache && !same_path(&layout.shaders_dir, &dest_shaders) {
        if fs::symlink_metadata(&dest_shaders).is_ok_and(|m| linked(&m)) {
            ensure_no_linked_ancestors(&dest_shaders, true)?;
            backups.link_note(&dest_shaders, "shader-cache-link.txt")?;
        } else {
            backups.copy(&dest_shaders, "shader-cache")?;
        }
    }
    if options.mods && !same_path(&layout.mods_dir, &target.mods_dir) {
        backups.copy(&target.mods_dir, "mods")?;
    }

    let mut plan = Plan::default();
    let mut imported_files = 0_u64;
    let mut imported_bytes = 0_u64;
    let mut retained_files = 0_u64;
    let mut deployed_files = 0_u64;
    let mut categories = Vec::new();
    let mut account = |stats: FileStats, copied: bool| {
        if copied {
            imported_files = imported_files.saturating_add(stats.files);
            imported_bytes = imported_bytes.saturating_add(stats.bytes);
        } else {
            retained_files = retained_files.saturating_add(stats.files);
        }
    };

    if options.configs {
        if layout.portable_marker.is_some() && !options.replace_launcher {
            warnings.push(
                "The legacy portable marker was not copied: enable Replace old launcher to convert this folder in place."
                    .into(),
            );
        }
        let mut touched = false;
        if let Some(source) = &layout.settings {
            let dest = target.settings();
            let bytes = fs::read(source)?;
            let (adapted, changes) = adapt_settings_bytes(&bytes, ctx.amd)?;
            adjustments.extend(changes);
            if distinct_payload(source, &dest, options.replace_launcher)?
                || fs::read(&dest).ok().as_deref() != Some(adapted.as_slice())
            {
                plan.stage_bytes(&dest, &adapted)?;
                account(
                    FileStats {
                        files: 1,
                        bytes: adapted.len() as u64,
                    },
                    true,
                );
            } else {
                account(file_stats(source), false);
            }
            touched = true;
        }
        if let Some(source) = &layout.bindings {
            if distinct_payload(source, &target.bindings, options.replace_launcher)? {
                let stats = plan.stage_file(source, &target.bindings)?;
                account(stats, true);
            } else {
                account(file_stats(source), false);
            }
            touched = true;
        }
        if let Some(source) = &layout.ultrawide {
            if distinct_payload(source, &target.ultrawide, options.replace_launcher)? {
                let stats = plan.stage_file(source, &target.ultrawide)?;
                account(stats, true);
            } else {
                account(file_stats(source), false);
            }
            touched = true;
        }
        if layout.launcher_config.is_some() {
            account(FileStats { files: 1, bytes: 0 }, true);
            touched = true;
        }
        if touched {
            categories.push("configs".into());
        }
    }

    if options.saves {
        if distinct_payload(&layout.saves_dir, &target.saves(), options.replace_launcher)? {
            let files = plan.stage_saves(&layout.data_dir, &target)?;
            account(
                FileStats {
                    files,
                    bytes: layout.install.saves.bytes,
                },
                true,
            );
        } else {
            account(layout.install.saves, false);
        }
        categories.push("saves".into());
    }

    if options.shader_cache {
        if distinct_payload(&layout.shaders_dir, &dest_shaders, options.replace_launcher)? {
            match options.cache_mode {
                CacheMode::Copy => {
                    let stats = plan.stage_tree(&layout.shaders_dir, &dest_shaders)?;
                    account(stats, true);
                }
                CacheMode::Link => {
                    plan.stage_cache_link(&layout.shaders_dir, &dest_shaders)?;
                    account(
                        FileStats {
                            files: layout.install.shader_cache.files,
                            bytes: 0,
                        },
                        true,
                    );
                }
            }
        } else {
            account(layout.install.shader_cache, false);
            if options.cache_mode == CacheMode::Link {
                warnings.push(
                    "The shader cache is already in place; it was kept as a regular directory."
                        .into(),
                );
            }
        }
        categories.push("shaderCache".into());
    }

    if options.mods {
        let mut touched = false;
        if layout.install.mods.files > 0 && plain_dir(&layout.mods_dir) {
            if distinct_payload(&layout.mods_dir, &target.mods_dir, options.replace_launcher)? {
                let stats =
                    plan.stage_merged_mods(&layout.mods_dir, &target.mods_dir, &mut warnings)?;
                account(stats, true);
            } else {
                account(tree_stats(&layout.mods_dir), false);
            }
            touched = true;
        }
        for (index, (relative, source)) in layout.vise.iter().enumerate() {
            let dest = target.runtime_dir.join(relative);
            if same_path(source, &dest) {
                account(
                    if source.is_dir() {
                        tree_stats(source)
                    } else {
                        file_stats(source)
                    },
                    false,
                );
                touched = true;
                continue;
            }
            ensure!(
                !inside(source, &dest) && !inside(&dest, source),
                "VISE source and destination overlap: {}",
                source.display()
            );
            backups.copy(&dest, &format!("vise-{index}"))?;
            let stats = if source.is_dir() {
                plan.stage_merged_mods(source, &dest, &mut warnings)?
            } else {
                plan.stage_file(source, &dest)?
            };
            account(stats, true);
            touched = true;
        }
        if !layout.vise.is_empty() && !plain_file(&target.runtime_dir.join("vise_core.dll")) {
            warnings.push(
                "VISE configuration and scripts were imported without the legacy loader; install or enable VISE in RAZKA to use them."
                    .into(),
            );
        }
        if touched {
            categories.push("mods".into());
        }
    }

    let mut legacy_backup_dir = None;
    if options.replace_launcher {
        let root = &target.base;
        let runtime = &ctx.config.paths.larp_exe;
        let runtime_dir = runtime.parent().context("RAZKA runtime has no parent")?;
        let shader_replace = if ctx.config.paths.shader_replace.as_os_str().is_empty() {
            runtime_dir.join("shader-replace")
        } else {
            ctx.config.paths.shader_replace.clone()
        };
        ensure!(
            plain_dir(&shader_replace) && tree_stats(&shader_replace).files > 0,
            "A complete RAZKA shader-replace folder is required to replace the legacy launcher"
        );
        let mut shader_deployed = 0_u64;
        for name in [
            "shader-replace",
            "d3d12",
            "fsr",
            "linux",
            "scripts",
            "licenses",
        ] {
            let source = if name == "shader-replace" {
                shader_replace.clone()
            } else {
                first_dir([
                    runtime_dir.join(name),
                    ctx.scan
                        .current_exe
                        .parent()
                        .unwrap_or(runtime_dir)
                        .join(name),
                ])
                .unwrap_or_default()
            };
            if source.as_os_str().is_empty() || !plain_dir(&source) {
                continue;
            }
            let dest = root.join(name);
            ensure!(
                !same_path(&source, &dest) && !inside(&source, &dest) && !inside(&dest, &source),
                "RAZKA runtime files overlap the replacement folder: {}",
                source.display()
            );
            backups.copy(&dest, &format!("replacement/{name}"))?;
            let stats = plan.stage_allowlisted_tree(&source, &dest, name, &mut warnings)?;
            if name == "shader-replace" {
                shader_deployed = stats.files;
            }
            deployed_files = deployed_files.saturating_add(stats.files);
        }
        ensure!(
            shader_deployed > 0,
            "The configured shader-replace folder has no RAZKA release shaders"
        );
        for name in [
            "SDL3.dll",
            "sdl3-license.txt",
            "LICENSE",
            "README.md",
            "CHANGELOG.md",
        ] {
            let launcher_dir = ctx.scan.current_exe.parent().unwrap_or(runtime_dir);
            if let Some(source) = first_file([
                runtime_dir.join(name),
                launcher_dir.join(name),
                ctx.scan.base.join(name),
            ]) {
                let dest = root.join(name);
                backups.copy(&dest, &format!("replacement/{name}"))?;
                let stats = plan.stage_file(&source, &dest)?;
                deployed_files = deployed_files.saturating_add(stats.files);
            }
        }

        for name in ["dlss", "dlss-int8", "streamline", "mfg", "xess"] {
            let retired = root.join(name);
            if plain_dir(&retired) {
                plan.move_to_archive(
                    &retired,
                    archive_path(root, &stamp, &format!("retired-{name}")),
                )?;
            }
        }
        for name in [
            "MFGUnlocker.dll",
            "MFGUnlocker.ini",
            "dlssg_sm86.dll",
            "nvngx_dlss.dll",
            "nvngx_dlssd.dll",
            "nvngx_dlssg.dll",
            "libxess.dll",
            "libxess_fg.dll",
            "libxell.dll",
            "sl.interposer.dll",
            "sl.common.dll",
            "sl.dlss_g.dll",
            "sl.reflex.dll",
            "sl.pcl.dll",
        ] {
            let retired = root.join(name);
            if plain_file(&retired) {
                plan.move_to_archive(
                    &retired,
                    archive_path(root, &stamp, &format!("retired-{name}")),
                )?;
            }
        }

        for name in ["larp.exe", "larp-launcher.exe"] {
            let old = root.join(name);
            if plain_file(&old) {
                plan.move_to_archive(&old, archive_path(root, &stamp, name))?;
            }
        }
        let runtime_dest = root.join("vodka.exe");
        let runtime_stats = plan.stage_file(runtime, &runtime_dest)?;
        deployed_files = deployed_files.saturating_add(runtime_stats.files);
        plan.archive_into(&runtime_dest, archive_path(root, &stamp, "vodka.exe"))?;
        let launcher_dest = root.join("razka-launcher.exe");
        let launcher_stats = plan.stage_file(&ctx.scan.current_exe, &launcher_dest)?;
        deployed_files = deployed_files.saturating_add(launcher_stats.files);
        plan.archive_into(
            &launcher_dest,
            archive_path(root, &stamp, "razka-launcher.exe"),
        )?;
        // Old executables move to backups\legacy-launcher, never deleted.
        let legacy_launcher = root.join("vodka-launcher.exe");
        if plain_file(&legacy_launcher) && !same_path(&legacy_launcher, &ctx.scan.current_exe) {
            plan.move_to_archive(
                &legacy_launcher,
                archive_path(root, &stamp, "vodka-launcher.exe"),
            )?;
        }

        let old_marker = root.join("vodka-portable.txt");
        let marker_bytes = if plain_file(&old_marker) {
            fs::read(&old_marker)?
        } else {
            Vec::new()
        };
        plan.stage_bytes(&root.join("razka-portable.txt"), &marker_bytes)?;
        if plain_file(&old_marker) {
            plan.move_to_archive(
                &old_marker,
                archive_path(root, &stamp, "vodka-portable.txt"),
            )?;
        }
        legacy_backup_dir = Some(root.join("backups/legacy-launcher"));
        categories.push("launcher".into());
    }

    // Save preferences only after every source has staged successfully. Both
    // the running launcher and an in-place replacement receive valid paths.
    if options.configs || options.replace_launcher {
        let bytes = next_config.export_bytes()?;
        if options.replace_launcher && !same_path(&active_config, &target_config) {
            plan.stage_bytes(&active_config, &bytes)?;
            if options.configs || !plain_file(&target_config) {
                plan.stage_bytes(&target_config, &bytes)?;
            }
        } else {
            plan.stage_bytes(&target_config, &bytes)?;
        }
    }

    if plan.changes.is_empty() {
        bail!("Nothing new to import from this installation");
    }
    backups.write_manifest(&layout.install.root, now)?;
    plan.commit().with_context(|| {
        format!(
            "The pre-migration backup is available at {}",
            backups.root.display()
        )
    })?;
    Ok(MigrationReport {
        backup_dir: backups.root,
        legacy_backup_dir,
        imported_files,
        imported_bytes,
        retained_files,
        deployed_files,
        categories,
        adjustments,
        warnings,
        cache_mode: options.shader_cache.then_some(options.cache_mode),
        replaced_launcher: options.replace_launcher,
        install_dir: target.base,
        config: next_config,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    static NEXT_TEST: AtomicU64 = AtomicU64::new(0);

    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "razka-legacy-test-{}-{}",
                std::process::id(),
                NEXT_TEST.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            // `migrate` resolves paths with `fs::canonicalize`. Resolve the
            // fixture root too so assertions hold on Windows, where %TEMP% can
            // be an 8.3 short path and canonicalize returns a verbatim path.
            Self(fs::canonicalize(&path).unwrap())
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn save_tree(data: &Path, text: &[u8]) {
        write(
            &data.join(TITLE).join("saves/profile/game/SARC0001/save"),
            text,
        );
    }

    fn context(temp: &Temp, source: &Path) -> (MigrateContext, PathBuf) {
        let razka = temp.0.join("RAZKA");
        let current_exe = razka.join("vodka-launcher.exe");
        let runtime = razka.join("vodka.exe");
        write(&current_exe, b"RAZKA-Launcher/1.0.0\0");
        write(&runtime, b"new runtime");
        write(
            &razka.join("shader-replace/0123456789abcdef.pixel.dxil"),
            b"shader",
        );
        let data = razka.join("data");
        let cache = razka.join("cache");
        let bindings = razka.join("bindings.ini");
        write(&settings::path(&data), b"[picture]\r\nupscaler = fsr\r\n");
        write(&bindings, b"Jump = Space\r\n");
        save_tree(&data, b"old save");
        let mut config = Config::default();
        config.paths.larp_exe = runtime.clone();
        config.paths.data_dir = data.clone();
        config.paths.cache_dir = cache.clone();
        config.paths.bindings = bindings.clone();
        let scan = ScanContext {
            current_exe,
            base: razka.clone(),
            data_dir: data,
            cache_dir: cache,
            mods_dir: razka.join("mods"),
            local_app_data: Some(temp.0.join("AppData/Local")),
            roaming_app_data: Some(temp.0.join("AppData/Roaming")),
        };
        let mut options_root = source.to_owned();
        if !options_root.exists() {
            options_root = temp.0.join("VODKA");
        }
        (
            MigrateContext {
                scan,
                config,
                amd: true,
            },
            options_root,
        )
    }

    fn vodka_fixture(root: &Path) {
        write(
            &root.join("vodka.exe"),
            b"VODKA-Launcher/0.7.0\0legacy runtime",
        );
        write(&root.join("vodka-launcher.exe"), b"legacy launcher");
        write(&root.join("vodka-portable.txt"), b"portable state");
        write(
            &root.join("data").join(TITLE).join("settings.ini"),
            concat!(
                "\u{feff}[picture]\r\n",
                "upscaler = dlss ; keep this comment\r\n",
                "frame_generator = dlss\r\n",
                "frame_generation = 8x\r\n",
                "reflex = on\r\n",
                "ray_reconstruction = on\r\n",
                "frame_warp = on\r\n",
                "first_person_fov = 97\r\n",
                "motion_blur = off\r\n",
                "; upscaler = dlss\r\n"
            )
            .as_bytes(),
        );
        write(
            &root.join("bindings.ini"),
            b"Enabled = 1\r\nSensitivity = 0.73\r\nJump = K, Space\r\n",
        );
        write(&root.join("ultrawide/uw-options.ini"), b"fov_scale=1.05\n");
        save_tree(&root.join("data"), b"imported save");
        write(&root.join("cache/shaders/a.dxil"), b"compiled");
        write(&root.join("mods/example.asi"), b"mod");
        write(&root.join("mods/vodka.exe"), b"must not be imported");
    }

    #[test]
    fn timestamp_is_utc_and_stable() {
        assert_eq!(timestamp(UNIX_EPOCH), "1970-01-01-00-00-00");
        assert_eq!(
            timestamp(UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000)),
            "2023-11-14-22-13-20"
        );
    }

    #[test]
    fn amd_ini_adaptation_preserves_unrelated_settings_and_comments() {
        let input = concat!(
            "\u{feff}[picture]\r\n",
            "upscaler = dlss   ; comment\r\n",
            "frame_generator=XeFG\r\n",
            "frame_generation = 8x\r\n",
            "reflex = 1\r\n",
            "ray_reconstruction = on\r\n",
            "frame_warp = on\r\n",
            "first_person_fov = 103\r\n",
            "vignette = off\r\n",
            "# reflex = on\r\n",
            "rebar_zero_copy = off\r\n"
        );
        let (out, changes) = adapt_amd_settings(input);
        assert!(out.starts_with("\u{feff}[picture]\r\nupscaler = auto   ; comment\r\n"));
        assert!(out.contains("frame_generator=auto\r\nframe_generation = 2x\r\n"));
        assert!(!out.contains("reflex = 1"));
        assert!(!out.contains("ray_reconstruction = on"));
        assert!(!out.contains("frame_warp = on"));
        assert!(out.contains("first_person_fov = 103\r\nvignette = off\r\n# reflex = on\r\n"));
        assert!(out.contains("rebar_zero_copy = off\r\n"));
        assert!(out.contains("[razka]\r\nrt_mode = hybrid_quarter\r\n"));
        assert!(!out.contains("rebar_zero_copy = auto"));
        assert_eq!(changes.len(), 7);
        let (again, _) = adapt_amd_settings(&out);
        assert_eq!(again, out);
    }

    #[test]
    fn detects_appdata_and_portable_siblings_with_sizes_and_versions() {
        let temp = Temp::new();
        let portable = temp.0.join("VODKA");
        vodka_fixture(&portable);
        let current = temp.0.join("RAZKA");
        write(&current.join("vodka-launcher.exe"), b"current");
        let appdata = temp.0.join("AppData/Local/larp");
        save_tree(&appdata.join("data"), b"save");
        let scan = ScanContext {
            current_exe: current.join("vodka-launcher.exe"),
            base: current.clone(),
            data_dir: current.join("data"),
            cache_dir: current.join("cache"),
            local_app_data: Some(temp.0.join("AppData/Local")),
            ..ScanContext::default()
        };
        let found = detect(&scan, None);
        let vodka = found.iter().find(|i| i.kind == "VODKA Portable").unwrap();
        assert_eq!(vodka.version.as_deref(), Some("0.7.0"));
        assert!(vodka.can_replace);
        assert_eq!(vodka.saves.files, 1);
        assert_eq!(vodka.shader_cache.bytes, 8);
        assert_eq!(
            found
                .iter()
                .filter(|i| i.kind == "LarpCity (AppData)")
                .count(),
            1
        );
        assert!(!found.iter().any(|i| same_path(&i.root, &current)));
        let chosen = detect(&scan, Some(&portable.join("data")));
        assert!(chosen[0].chosen);
        assert_eq!(
            chosen
                .iter()
                .filter(|i| same_path(&i.root, &portable))
                .count(),
            1
        );
    }

    #[test]
    fn fake_vodka_import_backs_up_adapts_and_preserves_bindings() {
        let temp = Temp::new();
        let source = temp.0.join("VODKA");
        vodka_fixture(&source);
        let (ctx, _) = context(&temp, &source);
        let report = migrate_at(
            &ctx,
            &MigrationOptions {
                source: source.clone(),
                mods: true,
                ..MigrationOptions::default()
            },
            UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000),
        )
        .unwrap();
        assert_eq!(
            report.backup_dir.file_name().unwrap().to_string_lossy(),
            "pre-migration-2023-11-14-22-13-20"
        );
        assert_eq!(
            fs::read(report.backup_dir.join("bindings.ini")).unwrap(),
            b"Jump = Space\r\n"
        );
        assert_eq!(
            fs::read(report.backup_dir.join("saves/profile/game/SARC0001/save")).unwrap(),
            b"old save"
        );
        let settings =
            fs::read_to_string(ctx.config.paths.data_dir.join(TITLE).join("settings.ini")).unwrap();
        assert!(settings.contains("upscaler = auto ; keep this comment"));
        assert!(settings.contains("frame_generator = auto"));
        assert!(settings.contains("frame_generation = 2x"));
        assert!(!settings.contains("reflex ="));
        assert!(!settings.contains("ray_reconstruction ="));
        assert!(!settings.contains("frame_warp ="));
        assert!(settings.contains("first_person_fov = 97"));
        assert!(settings.contains("motion_blur = off"));
        assert!(settings.contains("rebar_zero_copy = auto"));
        assert!(settings.contains("rt_mode = hybrid_quarter"));
        assert_eq!(
            fs::read(&ctx.config.paths.bindings).unwrap(),
            b"Enabled = 1\r\nSensitivity = 0.73\r\nJump = K, Space\r\n"
        );
        assert_eq!(
            fs::read(
                ctx.config
                    .paths
                    .data_dir
                    .join(TITLE)
                    .join("saves/profile/game/SARC0001/save")
            )
            .unwrap(),
            b"imported save"
        );
        assert_eq!(
            fs::read(ctx.config.paths.cache_dir.join("shaders/a.dxil")).unwrap(),
            b"compiled"
        );
        assert_eq!(
            fs::read(ctx.scan.base.join("mods/example.asi")).unwrap(),
            b"mod"
        );
        assert!(!ctx.scan.base.join("mods/vodka.exe").exists());
        assert!(report.adjustments.iter().any(|s| s.contains("dlss → auto")));
    }

    #[test]
    fn linked_cache_is_staged_without_copying_and_can_be_replaced() {
        let temp = Temp::new();
        let source = temp.0.join("VODKA");
        vodka_fixture(&source);
        let (ctx, _) = context(&temp, &source);
        let report = migrate(
            &ctx,
            &MigrationOptions {
                source: source.clone(),
                configs: false,
                saves: false,
                cache_mode: CacheMode::Link,
                ..MigrationOptions::default()
            },
        )
        .unwrap();
        assert_eq!(report.cache_mode, Some(CacheMode::Link));
        assert_eq!(report.imported_bytes, 0);
        let link = ctx.config.paths.cache_dir.join("shaders");
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(link.join("a.dxil")).unwrap(), b"compiled");
        assert_eq!(
            fs::read(report.backup_dir.join("settings.ini")).unwrap(),
            b"[picture]\r\nupscaler = fsr\r\n"
        );
    }

    #[test]
    fn replace_in_place_archives_executables_and_converts_portable_marker() {
        let temp = Temp::new();
        let source = temp.0.join("VODKA");
        vodka_fixture(&source);
        let (ctx, _) = context(&temp, &source);
        write(
            &ctx.scan.base.join("shader-replace/.shader-pack-version"),
            b"foreign-victory-pack",
        );
        write(
            &ctx.scan.base.join("shader-replace/notes.txt"),
            b"not a release shader",
        );
        write(&source.join("dlss/nvngx_dlss.dll"), b"retired runtime");
        write(&source.join("MFGUnlocker.dll"), b"retired unlocker");
        let report = migrate(
            &ctx,
            &MigrationOptions {
                source: source.clone(),
                replace_launcher: true,
                ..MigrationOptions::default()
            },
        )
        .unwrap();
        let archive = source.join("backups/legacy-launcher");
        assert_eq!(
            fs::read(archive.join("vodka.exe")).unwrap(),
            b"VODKA-Launcher/0.7.0\0legacy runtime"
        );
        assert_eq!(
            fs::read(archive.join("vodka-launcher.exe")).unwrap(),
            b"legacy launcher"
        );
        assert_eq!(
            fs::read(archive.join("vodka-portable.txt")).unwrap(),
            b"portable state"
        );
        assert!(!source.join("vodka-portable.txt").exists());
        assert_eq!(
            fs::read(source.join("razka-portable.txt")).unwrap(),
            b"portable state"
        );
        assert_eq!(fs::read(source.join("vodka.exe")).unwrap(), b"new runtime");
        assert_eq!(
            fs::read(source.join("razka-launcher.exe")).unwrap(),
            b"RAZKA-Launcher/1.0.0\0"
        );
        assert!(!source.join("vodka-launcher.exe").exists());
        assert_eq!(
            fs::read(
                source
                    .join("data")
                    .join(TITLE)
                    .join("saves/profile/game/SARC0001/save")
            )
            .unwrap(),
            b"imported save"
        );
        assert!(report.backup_dir.join("settings.ini").is_file());
        assert_eq!(report.config.paths.larp_exe, source.join("vodka.exe"));
        assert!(report.deployed_files >= 3);
        assert!(
            source
                .join("shader-replace/0123456789abcdef.pixel.dxil")
                .is_file()
        );
        assert!(!source.join("shader-replace/.shader-pack-version").exists());
        assert!(!source.join("shader-replace/notes.txt").exists());
        assert!(!source.join("dlss").exists());
        assert!(!source.join("MFGUnlocker.dll").exists());
        assert_eq!(fs::read(archive.join("retired-dlss/nvngx_dlss.dll")).unwrap(), b"retired runtime");
        assert_eq!(fs::read(archive.join("retired-MFGUnlocker.dll")).unwrap(), b"retired unlocker");
    }

    #[test]
    fn utf16_settings_keep_encoding_and_vendor_cleanup_does_not_need_radeon_defaults() {
        let text = "\u{feff}[picture]\r\nupscaler = dlss ; note\r\nfirst_person_fov = 91\r\n";
        let mut utf16 = Vec::new();
        for unit in text.encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        let (adapted, _) = adapt_settings_bytes(&utf16, true).unwrap();
        assert!(adapted.starts_with(&[0xff, 0xfe]));
        let decoded = decode_ini(&adapted).unwrap();
        assert!(decoded.contains("upscaler = auto ; note\r\nfirst_person_fov = 91\r\n"));

        let temp = Temp::new();
        let source = temp.0.join("VODKA");
        vodka_fixture(&source);
        let (mut ctx, _) = context(&temp, &source);
        ctx.amd = false;
        let report = migrate(
            &ctx,
            &MigrationOptions {
                source,
                saves: false,
                shader_cache: false,
                ..MigrationOptions::default()
            },
        )
        .unwrap();
        assert!(!report.adjustments.is_empty());
        let settings = fs::read_to_string(settings::path(&ctx.config.paths.data_dir)).unwrap();
        assert!(settings.contains("upscaler = auto"));
        assert!(!settings.contains("reflex ="));
        assert!(!settings.contains("rebar_zero_copy"));
    }

    #[test]
    fn portable_replacement_pulls_external_paths_into_the_install() {
        let temp = Temp::new();
        let source = temp.0.join("VODKA");
        vodka_fixture(&source);
        let external = temp.0.join("external");
        write(
            &settings::path(&external.join("data")),
            b"[picture]\r\nupscaler = dlss\r\n",
        );
        save_tree(&external.join("data"), b"external save");
        write(
            &external.join("cache/shaders/external.dxil"),
            b"external cache",
        );
        write(&external.join("custom-bindings.ini"), b"Jump = E\r\n");
        let mut legacy = Config::default();
        legacy.paths.data_dir = external.join("data");
        legacy.paths.cache_dir = external.join("cache");
        legacy.paths.bindings = external.join("custom-bindings.ini");
        write(
            &source.join("launcher-settings.json"),
            &serde_json::to_vec(&legacy).unwrap(),
        );
        let (ctx, _) = context(&temp, &source);
        let report = migrate(
            &ctx,
            &MigrationOptions {
                source: source.clone(),
                replace_launcher: true,
                ..MigrationOptions::default()
            },
        )
        .unwrap();
        assert_eq!(report.config.paths.data_dir, source.join("data"));
        assert_eq!(report.config.paths.cache_dir, source.join("cache"));
        assert_eq!(report.config.paths.bindings, source.join("bindings.ini"));
        assert_eq!(
            fs::read(source.join("bindings.ini")).unwrap(),
            b"Jump = E\r\n"
        );
        assert_eq!(
            fs::read(source.join("cache/shaders/external.dxil")).unwrap(),
            b"external cache"
        );
        assert_eq!(
            fs::read(
                source
                    .join("data")
                    .join(TITLE)
                    .join("saves/profile/game/SARC0001/save")
            )
            .unwrap(),
            b"external save"
        );
    }

    #[test]
    fn failed_final_rename_restores_the_displaced_original() {
        let temp = Temp::new();
        let dest = temp.0.join("active/settings.ini");
        write(&dest, b"original");
        let mut change = Change {
            dest: dest.clone(),
            staged: Some(temp.0.join("missing-payload")),
            trash: temp.0.join("holding/original"),
            archive: None,
            allow_linked_leaf: false,
            displaced: false,
            archived: false,
            installed: false,
        };
        fs::create_dir_all(change.trash.parent().unwrap()).unwrap();
        assert!(change.apply().is_err());
        change.rollback().unwrap();
        assert_eq!(fs::read(dest).unwrap(), b"original");
    }

    #[test]
    fn invalid_save_tree_aborts_before_touching_active_files() {
        let temp = Temp::new();
        let source = temp.0.join("VODKA");
        vodka_fixture(&source);
        // A hash-shaped directory with no readable version blocks the import.
        let broken = source
            .join("data")
            .join(TITLE)
            .join("saves/profile/game/SARC0002~0123456789abcdef/v1");
        write(&broken.join("manifest"), b"torn");
        let (ctx, _) = context(&temp, &source);
        let before = fs::read(&ctx.config.paths.bindings).unwrap();
        let error = migrate(
            &ctx,
            &MigrationOptions {
                source: source.clone(),
                ..MigrationOptions::default()
            },
        )
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("Unusable save containers"),
            "{error:#}"
        );
        assert_eq!(fs::read(&ctx.config.paths.bindings).unwrap(), before);
        assert_eq!(
            fs::read(
                ctx.config
                    .paths
                    .data_dir
                    .join(TITLE)
                    .join("saves/profile/game/SARC0001/save")
            )
            .unwrap(),
            b"old save"
        );
        assert!(ctx.scan.base.join("backups").read_dir().unwrap().count() == 1);
        assert!(fs::read_dir(&ctx.scan.base).unwrap().all(|e| {
            !e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".razka-migration-")
        }));
    }
}
