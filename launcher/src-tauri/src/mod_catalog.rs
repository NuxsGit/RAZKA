//! Untrusted public PortWatch catalogue metadata; never download or execute mods.
use std::{io::Read, time::Duration};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

const CATALOG: &str = "https://api.github.com/repos/4lwayz/portwatch-vi/contents/data/mods.json";
const MAX_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Deserialize)]
struct Catalog {
    #[serde(default)]
    mods: Vec<RawMod>,
}

#[derive(Deserialize)]
struct RawMod {
    name: String,
    repo: String,
    #[serde(default)]
    forge: Option<String>,
    #[serde(default)]
    category: String,
    gh: Option<RawGithub>,
}

#[derive(Deserialize)]
struct RawGithub {
    description: Option<String>,
    licence: Option<String>,
    stars: Option<u64>,
    #[serde(default)]
    archived: bool,
}

#[derive(Serialize)]
pub struct CatalogMod {
    name: String,
    repo: String,
    category: String,
    description: String,
    licence: String,
    stars: u64,
}

/// Restrict links to a single GitHub owner/repository, never a URL or path.
pub fn valid_repo(repo: &str) -> bool {
    let mut parts = repo.split('/');
    let valid = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None) if valid(a) && valid(b))
}

fn parse(bytes: &[u8]) -> Result<Vec<CatalogMod>> {
    let catalog: Catalog = serde_json::from_slice(bytes).context("Invalid PortWatch catalogue")?;
    let mut mods: Vec<_> = catalog
        .mods
        .into_iter()
        .filter_map(|m| {
            let gh = m.gh?;
            if m.forge.as_deref().is_some_and(|forge| forge != "github")
                || !valid_repo(&m.repo)
                || gh.archived
                || m.name.trim().is_empty()
            {
                return None;
            }
            Some(CatalogMod {
                name: m.name.chars().take(120).collect(),
                repo: m.repo,
                category: m.category.chars().take(60).collect(),
                description: gh
                    .description
                    .unwrap_or_default()
                    .chars()
                    .take(300)
                    .collect(),
                licence: gh.licence.unwrap_or_default().chars().take(80).collect(),
                stars: gh.stars.unwrap_or(0),
            })
        })
        .take(500)
        .collect();
    mods.sort_by(|a, b| b.stars.cmp(&a.stars).then_with(|| a.name.cmp(&b.name)));
    Ok(mods)
}

pub fn fetch() -> Result<Vec<CatalogMod>> {
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("RAZKA-Mod-Catalog")
        .build()?;
    let response = client
        .get(CATALOG)
        .header(reqwest::header::ACCEPT, "application/vnd.github.raw+json")
        .send()?
        .error_for_status()?;
    let mut bytes = Vec::new();
    response.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "PortWatch catalogue is too large"
    );
    parse(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_github_repository_names_are_allowed() {
        for good in ["owner/repo", "Some-owner/project.name_1"] {
            assert!(valid_repo(good));
        }
        for bad in [
            "",
            "https://evil/x",
            "a/../b",
            "a/..",
            "a/b?x=1",
            "a\\b",
            "a/b/c",
            "a/b#x",
        ] {
            assert!(!valid_repo(bad), "{bad}");
        }
    }

    #[test]
    fn filters_archived_and_invalid_entries_and_sorts() {
        let json = br#"{"mods":[{"name":"B","repo":"o/b","gh":{"stars":1}},
        {"name":"A","repo":"o/a","gh":{"stars":2}},{"name":"bad","repo":"../x","gh":{}},
        {"name":"old","repo":"o/old","gh":{"archived":true}},
        {"name":"other forge","repo":"o/project","forge":"gitlab","gh":{}}]}"#;
        let got = parse(json).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].name, "A");
        assert_eq!(got[1].name, "B");
    }
}
