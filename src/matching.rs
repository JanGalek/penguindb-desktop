use crate::launchers::config_home;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashMap;
use std::fs;

const API_BASE: &str = "https://penguindb.jangalek.dev";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchedGame {
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub report_count: u32,
    pub rating: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ManualLink {
    pub slug: String,
    pub title: String,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ManualLinks {
    #[serde(deserialize_with = "deserialize_links")]
    links: HashMap<String, Vec<ManualLink>>,
}

fn deserialize_links<'de, D>(deserializer: D) -> Result<HashMap<String, Vec<ManualLink>>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = HashMap::<String, serde_json::Value>::deserialize(deserializer)?;
    raw.into_iter()
        .map(|(key, value)| {
            let links = if value.is_array() {
                serde_json::from_value(value)
            } else {
                serde_json::from_value(value).map(|link| vec![link])
            }
            .map_err(serde::de::Error::custom)?;
            Ok((key, links))
        })
        .collect()
}

#[derive(Clone, Deserialize)]
pub struct SearchResults {
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub page: u32,
    #[serde(default)]
    pub pages: u32,
    #[serde(default)]
    pub games: Vec<MatchedGame>,
}

impl ManualLinks {
    fn path() -> std::path::PathBuf {
        config_home()
            .join("penguindb-desktop")
            .join("native-matches.json")
    }

    pub fn load() -> Result<Self, String> {
        let path = Self::path();
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|error| {
                format!("Invalid native game links in {}: {error}", path.display())
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("Cannot read {}: {error}", path.display())),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        let parent = path
            .parent()
            .ok_or_else(|| "Invalid native game links path".to_string())?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("Cannot create {}: {error}", parent.display()))?;
        let temporary = path.with_extension("json.tmp");
        let contents = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        fs::write(&temporary, contents)
            .map_err(|error| format!("Cannot write {}: {error}", temporary.display()))?;
        fs::rename(&temporary, &path)
            .map_err(|error| format!("Cannot replace {}: {error}", path.display()))
    }

    pub fn get(&self, kind: &str, id: &str) -> Option<&[ManualLink]> {
        self.links
            .get(&link_key(kind, id))
            .filter(|links| !links.is_empty())
            .map(Vec::as_slice)
    }

    pub fn set(&mut self, kind: &str, id: &str, game: &MatchedGame) {
        self.links.insert(
            link_key(kind, id),
            vec![ManualLink {
                slug: game.slug.clone(),
                title: game.title.clone(),
            }],
        );
    }

    pub fn add(&mut self, kind: &str, id: &str, game: &MatchedGame) {
        let links = self.links.entry(link_key(kind, id)).or_default();
        if !links.iter().any(|link| link.slug == game.slug) {
            links.push(ManualLink {
                slug: game.slug.clone(),
                title: game.title.clone(),
            });
        }
    }

    pub fn remove_one(&mut self, kind: &str, id: &str, slug: &str) -> bool {
        let key = link_key(kind, id);
        let Some(links) = self.links.get_mut(&key) else {
            return false;
        };
        let original_len = links.len();
        links.retain(|link| link.slug != slug);
        let removed = links.len() != original_len;
        if links.is_empty() {
            self.links.remove(&key);
        }
        removed
    }

    pub fn remove(&mut self, kind: &str, id: &str) -> bool {
        self.links.remove(&link_key(kind, id)).is_some()
    }
}

fn link_key(kind: &str, id: &str) -> String {
    format!("{kind}:{id}")
}

pub async fn search_games(query: &str, per_page: u32) -> Result<Vec<MatchedGame>, String> {
    Ok(search_catalog(query, 1, per_page, "").await?.games)
}

pub async fn search_catalog(
    query: &str,
    page: u32,
    per_page: u32,
    sort: &str,
) -> Result<SearchResults, String> {
    let page = page.to_string();
    let per_page = per_page.to_string();
    let mut parameters = vec![
        ("q", query),
        ("page", page.as_str()),
        ("perPage", per_page.as_str()),
    ];
    if !sort.is_empty() {
        parameters.push(("sort", sort));
    }
    let path = api_path("/games", &parameters)?;
    let value =
        crate::api::request(reqwest::Method::GET, API_BASE.to_string(), path, None, None).await?;
    serde_json::from_value::<SearchResults>(value)
        .map_err(|error| format!("Invalid game search response: {error}"))
}

pub async fn find_match(
    kind: &str,
    id: &str,
    title: &str,
    nonsteam: bool,
    manual: Option<Vec<ManualLink>>,
) -> Result<Option<MatchedGame>, String> {
    if let Some(manual) = manual {
        let mut fallback = None;
        for link in manual {
            let hit = search_games(&link.title, 10)
                .await?
                .into_iter()
                .find(|game| game.slug == link.slug);
            if hit.is_some() {
                return Ok(hit);
            }
            if fallback.is_none() {
                fallback = Some(MatchedGame {
                    slug: link.slug,
                    title: link.title,
                    cover: None,
                    report_count: 0,
                    rating: None,
                });
            }
        }
        return Ok(fallback);
    }

    if kind == "steam" && !nonsteam {
        let path = api_path("/lookup", &[("launcher", "steam"), ("id", id)])?;
        let value =
            crate::api::request(reqwest::Method::GET, API_BASE.to_string(), path, None, None)
                .await?;
        let response = serde_json::from_value::<SearchResults>(value)
            .map_err(|error| format!("Invalid Steam lookup response: {error}"))?;
        if let Some(game) = response.games.into_iter().next() {
            return Ok(Some(game));
        }
    }

    if title.is_empty() {
        return Ok(None);
    }
    let games = search_games(title, 8).await?;
    let normalized_title = normalize_title(title);
    Ok(games
        .into_iter()
        .find(|game| normalize_title(&game.title) == normalized_title))
}

fn api_path(path: &str, parameters: &[(&str, &str)]) -> Result<String, String> {
    let mut url = reqwest::Url::parse(API_BASE).map_err(|error| error.to_string())?;
    url.set_path(&format!("/api/v1{path}"));
    url.query_pairs_mut()
        .extend_pairs(parameters.iter().copied());
    let query = url.query().unwrap_or_default();
    Ok(format!("{path}?{query}"))
}

fn normalize_title(title: &str) -> String {
    let mut normalized = String::new();
    let mut previous_space = true;
    for character in title.to_lowercase().chars() {
        if matches!(character, '®' | '™' | '©') {
            continue;
        }
        if character.is_alphanumeric() {
            normalized.push(character);
            previous_space = false;
        } else if !previous_space {
            normalized.push(' ');
            previous_space = true;
        }
    }
    normalized.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(title: &str) -> MatchedGame {
        MatchedGame {
            slug: title.to_lowercase().replace(' ', "-"),
            title: title.into(),
            cover: None,
            report_count: 1,
            rating: Some("Gold".into()),
        }
    }

    #[test]
    fn reads_single_and_multiple_legacy_manual_links() {
        let links: ManualLinks = serde_json::from_value(serde_json::json!({
            "links": {
                "steam:1": {"slug": "one", "title": "One"},
                "lutris:2": [
                    {"slug": "two", "title": "Two"},
                    {"slug": "three", "title": "Three"}
                ]
            }
        }))
        .unwrap();
        assert_eq!(links.get("steam", "1").unwrap().len(), 1);
        assert_eq!(links.get("lutris", "2").unwrap().len(), 2);
    }

    #[test]
    fn adds_and_removes_individual_manual_links() {
        let mut links = ManualLinks::default();
        links.add("steam", "1", &game("One"));
        links.add("steam", "1", &game("Two"));
        links.add("steam", "1", &game("Two"));
        assert_eq!(links.get("steam", "1").unwrap().len(), 2);
        assert!(links.remove_one("steam", "1", "one"));
        assert_eq!(links.get("steam", "1").unwrap()[0].slug, "two");
    }

    #[test]
    fn exact_title_matching_normalizes_punctuation_and_trademarks() {
        let candidates = [game("Baldur’s Gate® 3"), game("Battle.net")];
        assert_eq!(
            candidates
                .iter()
                .find(|candidate| normalize_title(&candidate.title)
                    == normalize_title("Baldur's Gate 3"))
                .map(|candidate| candidate.slug.as_str()),
            Some("baldur’s-gate®-3")
        );
    }

    #[test]
    fn exact_title_matching_does_not_make_fuzzy_guesses() {
        let candidates = [game("Battlement")];
        let wanted = normalize_title("Battle.net");
        assert!(!candidates
            .iter()
            .any(|candidate| normalize_title(&candidate.title) == wanted));
    }

    #[test]
    fn encodes_search_and_lookup_query_parameters() {
        assert_eq!(
            api_path("/games", &[("q", "A Game & More"), ("page", "1")]).unwrap(),
            "/games?q=A+Game+%26+More&page=1"
        );
        assert_eq!(
            api_path(
                "/games",
                &[
                    ("q", ""),
                    ("page", "2"),
                    ("perPage", "24"),
                    ("sort", "popular")
                ]
            )
            .unwrap(),
            "/games?q=&page=2&perPage=24&sort=popular"
        );
    }
}
