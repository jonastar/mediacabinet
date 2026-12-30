//! Proposes a layout template from the folders already on a root, for the user
//! to confirm when the root is added.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use utoipa::ToSchema;

use super::group::{group, id_tags, is_season_folder, without_ids};
use super::template::{ID_TOKENS, LibraryKind, Template};
use crate::parse::parse;

static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(19|20)\d{2}$").unwrap());
static TRAILING_YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(\d{4}\)\s*$").unwrap());
static PADDED_SEASON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^season 0\d$").unwrap());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Proposal {
    pub template: String,
    /// Why this template, in a sentence.
    pub reason: String,
    pub files: usize,
    /// Files the template groups into an item folder.
    pub grouped: usize,
    /// Series or movies it finds: one per item folder, and one per loose movie file,
    /// which is matched by its own name. Extras such as samples don't count.
    pub titles: usize,
    /// Seasons across the series, by folder or file name. Specials don't count.
    pub seasons: usize,
    /// The first few titles, without provider IDs, e.g. "Night Harbor (2019)".
    pub examples: Vec<String>,
}

/// `paths` are relative video paths under the root.
pub fn propose(paths: &[String], kind: LibraryKind) -> Proposal {
    if kind == LibraryKind::Folders {
        return Proposal {
            template: kind.default_template().to_string(),
            reason: "Folders are shown as they are, and nothing here is ever changed.".into(),
            files: paths.len(),
            grouped: paths.len(),
            titles: 0,
            seasons: 0,
            examples: Vec::new(),
        };
    }
    if paths.is_empty() {
        return finish(
            kind.default_template().to_string(),
            "No videos yet, so this is the default.".into(),
            paths,
            kind,
        );
    }
    let dirs: Vec<Vec<&str>> = paths
        .iter()
        .map(|p| {
            let mut parts: Vec<&str> = p.split('/').collect();
            parts.pop();
            parts
        })
        .collect();

    // TV: the level holding season folders sits below the series folder.
    let mut season_levels: HashMap<usize, usize> = HashMap::new();
    let mut season_names = Vec::new();
    if kind == LibraryKind::Tv {
        for d in &dirs {
            if let Some(i) = d.iter().position(|c| is_season_folder(c)) {
                *season_levels.entry(i).or_default() += 1;
                season_names.push(d[i]);
            }
        }
    }
    let with_seasons: usize = season_levels.values().sum();
    let (item_depth, season_segment) = match most_common(&season_levels) {
        Some(level) if level > 0 && with_seasons * 2 >= paths.len() => {
            let padded = season_names
                .iter()
                .filter(|n| PADDED_SEASON.is_match(n))
                .count();
            let numbered = season_names
                .iter()
                .filter(|n| n.to_lowercase().starts_with("season "))
                .count();
            let segment = if padded * 2 >= numbered {
                "Season {season:00}"
            } else {
                "Season {season}"
            };
            (level - 1, Some(segment))
        }
        _ => {
            // No season folders: the folder holding the files is the item folder.
            let mut depths: HashMap<usize, usize> = HashMap::new();
            for d in dirs.iter().filter(|d| !d.is_empty()) {
                *depths.entry(d.len() - 1).or_default() += 1;
            }
            match most_common(&depths) {
                Some(depth) => (depth, None),
                None => {
                    let reason = "Every video sits directly in the folder, so there are no item folders yet; \
                                  this is the default."
                        .to_string();
                    return finish(kind.default_template().to_string(), reason, paths, kind);
                }
            }
        }
    };

    let mut segments = Vec::new();
    let mut grouping_notes = Vec::new();
    for level in 0..item_depth {
        let values: HashSet<&str> = dirs.iter().filter_map(|d| d.get(level).copied()).collect();
        // A constant level is kept as it is, unless its name has braces, which a
        // template would read as a token.
        let constant = values
            .iter()
            .next()
            .filter(|v| values.len() == 1 && !v.contains(['{', '}']));
        let segment = if let Some(constant) = constant {
            constant.to_string()
        } else if values.iter().all(|v| YEAR.is_match(v)) {
            grouping_notes.push("years");
            "{year}".into()
        } else if values.iter().all(|v| v.chars().count() == 1) {
            grouping_notes.push("letters");
            "{letter}".into()
        } else {
            grouping_notes.push("categories");
            "{genre}".into()
        };
        segments.push(segment);
    }

    let item = kind.item_token();
    let item_names: Vec<&str> = dirs
        .iter()
        .filter_map(|d| d.get(item_depth).copied())
        .collect();
    let with_year = item_names
        .iter()
        .filter(|n| TRAILING_YEAR.is_match(&without_ids(n)))
        .count();
    let mut item_folder = if kind == LibraryKind::Movies && with_year * 2 >= item_names.len().max(1)
    {
        format!("{{{item}}} ({{year}})")
    } else {
        format!("{{{item}}}")
    };
    let folders: HashSet<&[&str]> = dirs.iter().filter_map(|d| d.get(..=item_depth)).collect();
    let tags = common_id_tags(folders.iter().map(|f| f[item_depth]), folders.len());
    for (_, tag) in &tags {
        item_folder.push(' ');
        item_folder.push_str(tag);
    }
    segments.push(item_folder);
    if let Some(season) = season_segment {
        segments.push(season.into());
    }
    segments.push("{filename}".into());

    let levels = |n: usize| {
        if n == 1 {
            "1 level".to_string()
        } else {
            format!("{n} levels")
        }
    };
    let mut reason = match season_segment {
        Some(_) => format!(
            "Season folders sit {} down, so the {item} folder is the one above them.",
            levels(item_depth + 2)
        ),
        None => format!(
            "Videos sit {} down, in one folder per {item}.",
            levels(item_depth + 1)
        ),
    };
    if !grouping_notes.is_empty() {
        reason.push_str(&format!(
            " Folders above it group by {}.",
            grouping_notes.join(" and ")
        ));
    }
    if !tags.is_empty() {
        let names: Vec<&str> = tags
            .iter()
            .map(|(provider, _)| match provider.as_str() {
                "tmdb" => "TMDB",
                "tvdb" => "TVDB",
                _ => "IMDb",
            })
            .collect();
        reason.push_str(&format!(
            " Most {item} folders have their {} ID in the name.",
            names.join(" and ")
        ));
    }
    finish(segments.join("/"), reason, paths, kind)
}

/// The ID tags more than half of `total` folders have, one per provider in its
/// most used style, in the order of `ID_TOKENS`.
fn common_id_tags<'a>(names: impl Iterator<Item = &'a str>, total: usize) -> Vec<(String, String)> {
    // Provider → style → folders.
    let mut found: HashMap<String, HashMap<String, usize>> = HashMap::new();
    for name in names {
        let mut seen = HashSet::new();
        for (provider, tag) in id_tags(name) {
            if seen.insert(provider.clone()) {
                *found.entry(provider).or_default().entry(tag).or_default() += 1;
            }
        }
    }
    ID_TOKENS
        .iter()
        .filter_map(|provider| {
            let styles = found.get(*provider)?;
            if styles.values().sum::<usize>() * 2 <= total {
                return None;
            }
            let (tag, _) = styles.iter().max_by_key(|(tag, count)| (**count, *tag))?;
            Some((provider.to_string(), tag.clone()))
        })
        .collect()
}

fn finish(template: String, reason: String, paths: &[String], kind: LibraryKind) -> Proposal {
    let parsed = Template::parse(&template, kind).expect("proposals are valid templates");
    let mut examples = Vec::new();
    let mut titles = HashSet::new();
    let mut seasons = HashSet::new();
    let mut grouped = 0;
    for path in paths {
        let group = group(&parsed, path);
        grouped += usize::from(group.is_some());
        let file = parse(path.rsplit('/').next().unwrap_or(path));
        if file.extra.is_some() {
            continue;
        }
        // As the matcher does: a loose movie is its own item, a loose episode has none.
        let (item, title, year) = match group {
            Some(g) => {
                if let Some(season) = g.hints.season.or(file.season).filter(|s| *s > 0) {
                    seasons.insert((g.item_folder.clone(), season));
                }
                (g.item_folder, g.hints.title, g.hints.year)
            }
            None if kind == LibraryKind::Movies => {
                (path.clone(), file.title.unwrap_or_default(), file.year)
            }
            None => continue,
        };
        if titles.insert(item) && examples.len() < 5 && !title.is_empty() {
            examples.push(match year {
                Some(year) => format!("{title} ({year})"),
                None => title,
            });
        }
    }
    Proposal {
        template,
        reason,
        files: paths.len(),
        grouped,
        titles: titles.len(),
        seasons: if kind == LibraryKind::Tv {
            seasons.len()
        } else {
            0
        },
        examples,
    }
}

fn most_common(counts: &HashMap<usize, usize>) -> Option<usize> {
    counts
        .iter()
        .max_by_key(|(level, count)| (**count, std::cmp::Reverse(**level)))
        .map(|(level, _)| *level)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn default_tv_layout() {
        let p = propose(
            &paths(&[
                "Night Harbor (2019)/Season 01/a.mkv",
                "Night Harbor (2019)/Season 02/b.mkv",
                "Glass Orchard/Season 01/c.mkv",
                "Glass Orchard/Specials/d.mkv",
            ]),
            LibraryKind::Tv,
        );
        assert_eq!(p.template, "{series}/Season {season:00}/{filename}");
        assert_eq!((p.files, p.grouped), (4, 4));
        assert_eq!((p.titles, p.seasons), (2, 3), "specials aren't a season");
        assert_eq!(p.examples, ["Night Harbor (2019)", "Glass Orchard"]);
    }

    #[test]
    fn counts_what_the_matcher_would_find() {
        let p = propose(
            &paths(&[
                "Night Harbor [tvdbid-123]/Night Harbor S01E01.mkv",
                "Night Harbor [tvdbid-123]/Night Harbor S02E01.mkv",
                "Night Harbor [tvdbid-123]/Night Harbor S02E02.mkv",
                "Paper Moons S01E01.mkv",
            ]),
            LibraryKind::Tv,
        );
        assert_eq!((p.files, p.grouped), (4, 3));
        assert_eq!(
            (p.titles, p.seasons),
            (1, 2),
            "a loose episode has no series"
        );
        assert_eq!(p.examples, ["Night Harbor"]);
    }

    #[test]
    fn grouped_by_year_and_genre() {
        let p = propose(
            &paths(&[
                "2021/Drama/Lantern Street/Season 01/a.mkv",
                "2008/Comedy/Paper Moons/Season 3/b.mkv",
                "2008/Comedy/Paper Moons/Season 3/c.mkv",
            ]),
            LibraryKind::Tv,
        );
        assert_eq!(
            p.template,
            "{year}/{genre}/{series}/Season {season}/{filename}"
        );
        assert!(p.reason.contains("years and categories"), "{}", p.reason);
    }

    #[test]
    fn flat_series_and_constant_levels() {
        let p = propose(
            &paths(&[
                "anime/Starfall Brigade/01.mkv",
                "anime/Starfall Brigade/02.mkv",
                "anime/Kitsune Road/01.mkv",
            ]),
            LibraryKind::Tv,
        );
        assert_eq!(p.template, "anime/{series}/{filename}");

        // Braces in a constant level's name would read as a token.
        let p = propose(
            &paths(&[
                "anime {jp}/Starfall Brigade/01.mkv",
                "anime {jp}/Kitsune Road/01.mkv",
            ]),
            LibraryKind::Tv,
        );
        assert_eq!(p.template, "{genre}/{series}/{filename}");
    }

    #[test]
    fn movies_with_years() {
        let p = propose(
            &paths(&[
                "Halfway Coast (2001)/a.mkv",
                "The Quiet Meridian (2014)/b.mkv",
                "loose.mkv",
            ]),
            LibraryKind::Movies,
        );
        assert_eq!(p.template, "{movie} ({year})/{filename}");
        assert_eq!((p.files, p.grouped), (3, 2));
        assert_eq!((p.titles, p.seasons), (3, 0), "a loose movie is its own");
    }

    #[test]
    fn ids_most_folders_have() {
        // Counted by folder, not by file, and one style per provider.
        let p = propose(
            &paths(&[
                "Night Harbor [tvdbid-1]/Season 1/a.mkv",
                "Glass Orchard [tvdbid-2]/Season 1/a.mkv",
                "Paper Moons [tvdb-3]/Season 1/a.mkv",
                "Lantern Street [tmdbid-4]/Season 1/a.mkv",
                "Lantern Street [tmdbid-4]/Season 1/b.mkv",
                "Lantern Street [tmdbid-4]/Season 1/c.mkv",
                "Lantern Street [tmdbid-4]/Season 1/d.mkv",
            ]),
            LibraryKind::Tv,
        );
        assert_eq!(
            p.template,
            "{series} [tvdbid-{tvdb}]/Season {season}/{filename}"
        );
        assert!(p.reason.contains("their TVDB ID"), "{}", p.reason);
        assert_eq!((p.grouped, p.titles), (7, 4));
        assert!(p.examples.contains(&"Lantern Street".to_string()));

        // After the year, in braces, and more than one.
        let p = propose(
            &paths(&[
                "Halfway Coast (2001) {imdb-tt1} {tmdb-1}/a.mkv",
                "The Quiet Meridian (2014) {imdb-tt2} {tmdb-2}/b.mkv",
                "Long Winter Road (1987)/c.mkv",
            ]),
            LibraryKind::Movies,
        );
        assert_eq!(
            p.template,
            "{movie} ({year}) {tmdb-{tmdb}} {imdb-{imdb}}/{filename}"
        );

        // Half isn't most, and AniDB has no token.
        let p = propose(
            &paths(&[
                "Night Harbor [tvdbid-1] [anidb-1]/a.mkv",
                "Glass Orchard [anidb-2]/b.mkv",
            ]),
            LibraryKind::Tv,
        );
        assert_eq!(p.template, "{series}/{filename}");
    }

    #[test]
    fn empty_or_flat_roots_get_the_default() {
        assert_eq!(
            propose(&[], LibraryKind::Tv).template,
            "{series}/Season {season:00}/{filename}"
        );
        assert_eq!(
            propose(&paths(&["a.mkv"]), LibraryKind::Movies).template,
            "{movie} ({year})/{filename}"
        );
    }
}
