use crate::launchers::config_home;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

const API_BASE: &str = crate::api::BASE_URL;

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

#[derive(Clone, Debug, Deserialize)]
pub struct SuggestedGame {
    #[serde(flatten)]
    pub game: MatchedGame,
    pub exact: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TitleCheck {
    pub games: Vec<SuggestedGame>,
    pub can_suggest: bool,
    pub requires_confirmation: bool,
}

impl TitleCheck {
    pub fn exact_match(&self) -> Option<MatchedGame> {
        let mut exact = self.games.iter().filter(|candidate| candidate.exact);
        let candidate = exact.next()?;
        exact.next().is_none().then(|| candidate.game.clone())
    }
}

pub async fn check_title(title: &str) -> Result<TitleCheck, String> {
    let path = api_path("/game-requests", &[("q", title.trim())])?;
    let value =
        crate::api::request(reqwest::Method::GET, API_BASE.to_string(), path, None, None).await?;
    serde_json::from_value(value).map_err(|error| format!("Invalid title check response: {error}"))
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
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    cached_games: HashMap<String, MatchedGame>,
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
        Self::load_from(&Self::path())
    }

    fn load_from(path: &Path) -> Result<Self, String> {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).map_err(|error| {
                format!("Invalid native game links in {}: {error}", path.display())
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("Cannot read {}: {error}", path.display())),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&Self::path())
    }

    fn save_to(&self, path: &Path) -> Result<(), String> {
        let parent = path
            .parent()
            .ok_or_else(|| "Invalid native game links path".to_string())?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("Cannot create {}: {error}", parent.display()))?;
        let temporary = path.with_extension("json.tmp");
        let contents = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        fs::write(&temporary, contents)
            .map_err(|error| format!("Cannot write {}: {error}", temporary.display()))?;
        fs::rename(&temporary, path)
            .map_err(|error| format!("Cannot replace {}: {error}", path.display()))
    }

    pub fn get(&self, kind: &str, id: &str) -> Option<&[ManualLink]> {
        self.links
            .get(&link_key(kind, id))
            .filter(|links| !links.is_empty())
            .map(Vec::as_slice)
    }

    pub fn set(&mut self, kind: &str, id: &str, game: &MatchedGame) {
        self.cached_games.insert(game.slug.clone(), game.clone());
        self.links.insert(
            link_key(kind, id),
            vec![ManualLink {
                slug: game.slug.clone(),
                title: game.title.clone(),
            }],
        );
        self.prune_cached_games();
    }

    pub fn add(&mut self, kind: &str, id: &str, game: &MatchedGame) {
        self.cached_games.insert(game.slug.clone(), game.clone());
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
        self.prune_cached_games();
        removed
    }

    pub fn remove(&mut self, kind: &str, id: &str) -> bool {
        let removed = self.links.remove(&link_key(kind, id)).is_some();
        self.prune_cached_games();
        removed
    }

    pub fn remember_match(&mut self, kind: &str, id: &str, game: &MatchedGame) {
        if self.get(kind, id).is_none() {
            self.set(kind, id, game);
        } else {
            self.cached_games.insert(game.slug.clone(), game.clone());
            self.prune_cached_games();
        }
    }

    pub fn cached_matches(&self) -> impl Iterator<Item = (String, MatchedGame)> + '_ {
        self.links.iter().filter_map(|(key, links)| {
            let link = links.first()?;
            let game = self.cached_games.get(&link.slug)?;
            (game.slug == link.slug).then(|| (key.clone(), game.clone()))
        })
    }

    fn prune_cached_games(&mut self) {
        let linked: HashSet<&str> = self
            .links
            .values()
            .flatten()
            .map(|link| link.slug.as_str())
            .collect();
        self.cached_games
            .retain(|slug, _| linked.contains(slug.as_str()));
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
    Ok(check_title(title).await?.exact_match())
}

fn api_path(path: &str, parameters: &[(&str, &str)]) -> Result<String, String> {
    let mut url = reqwest::Url::parse(API_BASE).map_err(|error| error.to_string())?;
    url.set_path(&format!("/api/v1{path}"));
    url.query_pairs_mut()
        .extend_pairs(parameters.iter().copied());
    let query = url.query().unwrap_or_default();
    Ok(format!("{path}?{query}"))
}

#[cfg(test)]
#[path = "../tests/unit/matching.rs"]
mod tests;
