//! Layout templates: how a root's folders are organised.

use std::collections::HashMap;

use regex::Regex;
use serde::Serialize;
use utoipa::ToSchema;

pub const DEFAULT_TV: &str = "{series}/Season {season:00}/{filename}";
pub const DEFAULT_MOVIES: &str = "{movie} ({year})/{filename}";
/// A folder library's only layout: it takes its folders as they are, so there's
/// nothing to choose. Roots still store a template, so this stands in for one.
pub const FOLDERS_TEMPLATE: &str = "{video}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryKind {
    Tv,
    Movies,
    /// Shows its folders as they are: every video is its own item, with no
    /// external metadata.
    Folders,
}

impl LibraryKind {
    pub fn parse(s: &str) -> Option<LibraryKind> {
        match s {
            "tv" => Some(LibraryKind::Tv),
            "movies" => Some(LibraryKind::Movies),
            "folders" => Some(LibraryKind::Folders),
            _ => None,
        }
    }

    /// The token that marks the item folder in this kind of library.
    pub fn item_token(self) -> &'static str {
        match self {
            LibraryKind::Tv => "series",
            LibraryKind::Movies => "movie",
            LibraryKind::Folders => "video",
        }
    }

    pub fn default_template(self) -> &'static str {
        match self {
            LibraryKind::Tv => DEFAULT_TV,
            LibraryKind::Movies => DEFAULT_MOVIES,
            LibraryKind::Folders => FOLDERS_TEMPLATE,
        }
    }
}

/// Where a token may appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Anywhere: grouping levels, the item folder or below it.
    Anywhere,
    /// Grouping levels and the item folder only.
    AboveFiles,
    /// The item folder, or below it (as a name).
    Item,
    /// Below the item folder.
    Below,
    /// The file name: the last segment, below the item folder.
    FileName,
}

/// Tokens for the title's ID at a provider. Each is written inside a tag that
/// matching reads back (`group::INLINE_ID`), e.g. `[tmdbid-{tmdb}]`; a title
/// without that ID gets no tag.
pub const ID_TOKENS: &[&str] = &["tmdb", "tvdb", "imdb"];

const TOKENS: &[(&str, Place)] = &[
    ("year", Place::Anywhere),
    ("genre", Place::AboveFiles),
    ("letter", Place::AboveFiles),
    ("series", Place::Item),
    ("movie", Place::Item),
    ("video", Place::Item),
    ("tmdb", Place::Item),
    ("tvdb", Place::Item),
    ("imdb", Place::Item),
    ("season", Place::Below),
    ("episode", Place::Below),
    ("absolute", Place::Below),
    ("title", Place::Below),
    ("edition", Place::Below),
    ("resolution", Place::Below),
    ("filename", Place::FileName),
    ("ext", Place::FileName),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Literal(String),
    /// A token, with a zero-padding width from `{season:00}`.
    Token {
        name: String,
        width: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub parts: Vec<Part>,
}

impl Segment {
    fn has(&self, name: &str) -> bool {
        self.parts
            .iter()
            .any(|p| matches!(p, Part::Token { name: n, .. } if n == name))
    }

    fn text(&self) -> String {
        self.parts
            .iter()
            .map(|p| match p {
                Part::Literal(s) => s.clone(),
                Part::Token { name, width: 0 } => format!("{{{name}}}"),
                Part::Token { name, width } => format!("{{{name}:{}}}", "0".repeat(*width)),
            })
            .collect()
    }

    /// Whether every ID token is inside a tag of its provider: `[tmdbid-{tmdb}]`,
    /// `[tmdb-{tmdb}]`, or either in braces.
    fn check_id_tags(&self) -> Result<(), TemplateError> {
        for (i, part) in self.parts.iter().enumerate() {
            let Part::Token { name, width } = part else {
                continue;
            };
            if !ID_TOKENS.contains(&name.as_str()) {
                continue;
            }
            let before = match i.checked_sub(1).map(|i| &self.parts[i]) {
                Some(Part::Literal(s)) => s.to_lowercase(),
                _ => String::new(),
            };
            let after = match self.parts.get(i + 1) {
                Some(Part::Literal(s)) => s.as_str(),
                _ => "",
            };
            let tagged = [('[', ']'), ('{', '}')].iter().any(|(open, close)| {
                after.starts_with(*close)
                    && (before.ends_with(&format!("{open}{name}-"))
                        || before.ends_with(&format!("{open}{name}id-")))
            });
            if !tagged || *width > 0 {
                return err(format!(
                    "Write {{{name}}} as a tag, so it can be read back: [{name}id-{{{name}}}]."
                ));
            }
        }
        Ok(())
    }

    /// A regex matching one path component, capturing each token by name.
    /// Repeated tokens (e.g. `{series}` twice) capture only the first time.
    fn regex(&self) -> Regex {
        let mut pattern = String::from("(?i)^");
        let mut seen = std::collections::HashSet::new();
        for part in &self.parts {
            match part {
                Part::Literal(s) => pattern.push_str(&regex::escape(s)),
                Part::Token { name, .. } => {
                    let body = match name.as_str() {
                        "year" => r"\d{4}",
                        "season" | "episode" | "absolute" => r"\d+",
                        "resolution" => r"\d{3,4}[pi]",
                        "letter" => r".",
                        "ext" | "tmdb" | "tvdb" | "imdb" => r"[A-Za-z0-9]+",
                        _ => r".+?",
                    };
                    if seen.insert(name.clone()) {
                        pattern.push_str(&format!("(?P<{name}>{body})"));
                    } else {
                        pattern.push_str(&format!("(?:{body})"));
                    }
                }
            }
        }
        pattern.push('$');
        Regex::new(&pattern).expect("template segments build valid regexes")
    }
}

#[derive(Debug, Clone)]
pub struct Template {
    pub segments: Vec<Segment>,
    /// Index of the segment holding `{series}` or `{movie}`.
    pub item_index: usize,
    regexes: Vec<Regex>,
}

impl PartialEq for Template {
    fn eq(&self, other: &Self) -> bool {
        self.segments == other.segments
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct TemplateError(pub String);

fn err<T>(message: impl Into<String>) -> Result<T, TemplateError> {
    Err(TemplateError(message.into()))
}

/// How a piece of a template is shown: grouping levels, the item folder, levels
/// below it, or a `/` separator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TemplateRole {
    Grouping,
    Item,
    Below,
    Separator,
}

impl TemplateRole {
    /// As it's serialised.
    pub fn as_str(self) -> &'static str {
        match self {
            TemplateRole::Grouping => "grouping",
            TemplateRole::Item => "item",
            TemplateRole::Below => "below",
            TemplateRole::Separator => "separator",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct TemplatePiece {
    pub text: String,
    pub role: TemplateRole,
}

impl Template {
    pub fn parse(source: &str, kind: LibraryKind) -> Result<Template, TemplateError> {
        let source = source.trim().trim_matches('/');
        if source.is_empty() {
            return err("The template is empty.");
        }
        if kind == LibraryKind::Folders && source != FOLDERS_TEMPLATE {
            return err("A folder library has no layout to choose: it shows folders as they are.");
        }
        let mut segments = Vec::new();
        for raw in source.split('/') {
            if raw.trim().is_empty() {
                return err("The template has an empty folder level (two slashes in a row).");
            }
            if raw.trim_start().starts_with('.') {
                return err(
                    "A folder or file name can't start with a dot: scans skip hidden ones.",
                );
            }
            let segment = parse_segment(raw)?;
            segment.check_id_tags()?;
            segments.push(segment);
        }

        let item = kind.item_token();
        for other_item in ["series", "movie", "video"] {
            if other_item != item && segments.iter().any(|s| s.has(other_item)) {
                return err(format!(
                    "{{{other_item}}} doesn't belong in this library; use {{{item}}}."
                ));
            }
        }
        // The first level with the item token is the item folder; later uses
        // (e.g. in the file name) are just its name.
        let Some(item_index) = segments.iter().position(|s| s.has(item)) else {
            return err(format!("The template needs a {{{item}}} folder."));
        };

        let last = segments.len() - 1;
        for (i, segment) in segments.iter().enumerate() {
            for part in &segment.parts {
                let Part::Token { name, .. } = part else {
                    continue;
                };
                let place = TOKENS
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, p)| *p)
                    .expect("parse_segment checks token names");
                let ok = match place {
                    Place::Anywhere => true,
                    Place::AboveFiles => i <= item_index,
                    Place::Item => i >= item_index,
                    Place::Below => i >= item_index,
                    Place::FileName => i == last && i > item_index,
                };
                if !ok {
                    let rule = match place {
                        Place::AboveFiles => "above or in the item folder",
                        Place::Below => "in or below the item folder",
                        Place::FileName => "in the last level, below the item folder",
                        _ => "in the item folder",
                    };
                    return err(format!("{{{name}}} can only be used {rule}."));
                }
            }
        }

        let regexes = segments.iter().map(Segment::regex).collect();
        Ok(Template {
            segments,
            item_index,
            regexes,
        })
    }

    pub fn source(&self) -> String {
        self.segments
            .iter()
            .map(Segment::text)
            .collect::<Vec<_>>()
            .join("/")
    }

    /// The template split for display, each level with its role.
    pub fn pieces(&self) -> Vec<TemplatePiece> {
        let mut pieces = Vec::new();
        for (i, segment) in self.segments.iter().enumerate() {
            if i > 0 {
                pieces.push(TemplatePiece {
                    text: "/".into(),
                    role: TemplateRole::Separator,
                });
            }
            let role = match i.cmp(&self.item_index) {
                std::cmp::Ordering::Less => TemplateRole::Grouping,
                std::cmp::Ordering::Equal => TemplateRole::Item,
                std::cmp::Ordering::Greater => TemplateRole::Below,
            };
            pieces.push(TemplatePiece {
                text: segment.text(),
                role,
            });
        }
        pieces
    }

    /// Whether the last level names the file (`{filename}` or a pattern with `{ext}`).
    pub fn names_files(&self) -> bool {
        let last = &self.segments[self.segments.len() - 1];
        self.segments.len() - 1 > self.item_index && (last.has("filename") || last.has("ext"))
    }

    /// Captures from matching path component `i` against segment `i`.
    pub(crate) fn captures(&self, i: usize, component: &str) -> Option<HashMap<String, String>> {
        let regex = self.regexes.get(i)?;
        let caps = regex.captures(component)?;
        Some(
            regex
                .capture_names()
                .flatten()
                .filter_map(|name| {
                    caps.name(name)
                        .map(|m| (name.to_string(), m.as_str().to_string()))
                })
                .collect(),
        )
    }

    /// Renders segments `range` with `values`. Missing values are an error naming
    /// the token, except IDs: their tag is left out.
    pub fn render_segments(
        &self,
        range: std::ops::Range<usize>,
        values: &HashMap<&str, String>,
    ) -> Result<Vec<String>, TemplateError> {
        let mut out = Vec::new();
        for segment in &self.segments[range] {
            let mut s = String::new();
            // The ID token whose tag was left out, until its closing bracket is too.
            let mut untagged = false;
            let mut left_out = None;
            for part in &segment.parts {
                match part {
                    Part::Literal(text) if untagged => {
                        s.push_str(&text[1..]);
                        untagged = false;
                    }
                    Part::Literal(text) => s.push_str(text),
                    Part::Token { name, .. }
                        if ID_TOKENS.contains(&name.as_str())
                            && !values.contains_key(name.as_str()) =>
                    {
                        let tag = s.rfind(['[', '{']).unwrap_or(s.len());
                        s.truncate(tag);
                        s.truncate(s.trim_end().len());
                        untagged = true;
                        left_out = Some(name);
                    }
                    Part::Token { name, width } => {
                        let Some(value) = values.get(name.as_str()) else {
                            return err(format!("No value for {{{name}}}."));
                        };
                        if *width > 0 && value.chars().all(|c| c.is_ascii_digit()) {
                            s.push_str(&format!("{value:0>width$}"));
                        } else {
                            s.push_str(&sanitize(value));
                        }
                    }
                }
            }
            if let Some(name) = left_out {
                s = s.trim().to_string();
                if s.is_empty() {
                    return err(format!("No value for {{{name}}}."));
                }
            }
            let name = visible(&s);
            if name.is_empty() {
                return err(format!("{} gives an empty name.", segment.text()));
            }
            out.push(name.to_string());
        }
        Ok(out)
    }
}

/// `name` without the dots it starts with, as in `.hack//SIGN`: scans skip
/// hidden files and folders. `.` and `..` leave nothing.
pub(crate) fn visible(name: &str) -> &str {
    if name.starts_with('.') {
        name.trim_start_matches(|c: char| c == '.' || c.is_whitespace())
    } else {
        name
    }
}

/// Makes a value safe as part of a path component. One with nothing left, such
/// as the title `...`, is `_`.
fn sanitize(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    match cleaned.trim().trim_end_matches('.') {
        "" => "_".into(),
        cleaned => cleaned.to_string(),
    }
}

/// Whether `text`, after a `{`, starts an ID tag in braces: `{tmdb-{tmdb}}`.
fn starts_id_tag(text: &str) -> bool {
    let text = text.to_lowercase();
    ID_TOKENS
        .iter()
        .any(|id| text == format!("{id}-") || text == format!("{id}id-"))
}

fn parse_segment(raw: &str) -> Result<Segment, TemplateError> {
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut chars = raw.chars();
    // Inside an ID tag in braces, whose closing brace is text.
    let mut in_tag = false;
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let mut inner = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some('{') if !in_tag && starts_id_tag(&inner) => {
                            literal.push('{');
                            literal.push_str(&std::mem::take(&mut inner));
                            in_tag = true;
                        }
                        Some('{') | None => return err(format!("Unclosed {{ in \"{raw}\".")),
                        Some(c) => inner.push(c),
                    }
                }
                let (name, format) = inner.split_once(':').unwrap_or((&inner, ""));
                let name = name.trim().to_lowercase();
                if !TOKENS.iter().any(|(n, _)| *n == name) {
                    let known: Vec<String> =
                        TOKENS.iter().map(|(n, _)| format!("{{{n}}}")).collect();
                    return err(format!(
                        "Unknown token {{{name}}}. Known tokens: {}.",
                        known.join(", ")
                    ));
                }
                if !format.chars().all(|c| c == '0') {
                    return err(format!(
                        "{{{name}:{format}}}: padding is written with zeros, e.g. {{{name}:00}}."
                    ));
                }
                if !literal.is_empty() {
                    parts.push(Part::Literal(std::mem::take(&mut literal)));
                }
                parts.push(Part::Token {
                    name,
                    width: format.len(),
                });
            }
            '}' if in_tag => {
                literal.push('}');
                in_tag = false;
            }
            '}' => return err(format!("Unmatched }} in \"{raw}\".")),
            c => literal.push(c),
        }
    }
    if !literal.is_empty() {
        parts.push(Part::Literal(literal));
    }
    Ok(Segment { parts })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tv(s: &str) -> Result<Template, TemplateError> {
        Template::parse(s, LibraryKind::Tv)
    }

    #[test]
    fn parses_the_spec_examples() {
        let t = tv(DEFAULT_TV).unwrap();
        assert_eq!(t.item_index, 0);
        assert!(t.names_files());
        let t = tv("{year}/{genre}/{series}/Season {season:00}/{filename}").unwrap();
        assert_eq!(t.item_index, 2);
        assert_eq!(
            t.source(),
            "{year}/{genre}/{series}/Season {season:00}/{filename}"
        );
        let t = tv("anime/{series}/{series} - {absolute:000} [{resolution}].{ext}").unwrap();
        assert_eq!(t.item_index, 1);
        // Files anywhere below the series folder.
        assert!(!tv("{series}").unwrap().names_files());
        assert!(Template::parse(DEFAULT_MOVIES, LibraryKind::Movies).is_ok());
    }

    #[test]
    fn explains_what_is_wrong() {
        let message = |s: &str| tv(s).unwrap_err().0;
        assert!(message("{genre}/Season {season}/{filename}").contains("needs a {series}"));
        assert!(message("{seriez}/{filename}").contains("Unknown token {seriez}"));
        assert!(message("{series}/{filename}/extra").contains("last level"));
        assert!(message("Season {season}/{series}/{filename}").contains("in or below"));
        assert!(message("{series}/{genre}/{filename}").contains("above or in"));
        assert!(message("{series}//{filename}").contains("empty folder level"));
        for hidden in [
            "../{series}/{filename}",
            "./{series}",
            ".tv/{series}",
            "{series}/.{title}",
        ] {
            assert!(message(hidden).contains("start with a dot"), "{hidden}");
        }
        assert!(message("{series}/Season {season:xx}").contains("padding"));
        assert!(message("{series/{filename}").contains("Unclosed"));
        assert!(message("{movie}/{filename}").contains("doesn't belong"));
    }

    #[test]
    fn names_are_never_hidden_or_empty() {
        let t = tv("{series}/Season {season}/{title}.{ext}").unwrap();
        let render = |series: &str, title: &str| {
            let values = HashMap::from([
                ("series", series.to_string()),
                ("season", "1".to_string()),
                ("title", title.to_string()),
                ("ext", "mkv".to_string()),
            ]);
            t.render_segments(0..3, &values).unwrap().join("/")
        };
        assert_eq!(
            render(".hack//SIGN", "...And Justice for All"),
            "hack--SIGN/Season 1/And Justice for All.mkv"
        );
        assert_eq!(render("...", " . "), "_/Season 1/_.mkv");
        assert_eq!(
            render("S.W.A.T.", "One... Two"),
            "S.W.A.T/Season 1/One... Two.mkv"
        );
    }

    #[test]
    fn id_tags() {
        for source in [
            "{series} [tmdbid-{tmdb}]/{filename}",
            "{series} ({year}) {tvdb-{tvdb}}/{filename}",
            "{series} [imdb-{imdb}] {tmdbid-{tmdb}}",
        ] {
            assert_eq!(tv(source).unwrap().source(), source);
        }
        for source in [
            "{series} {tmdb}/{filename}",
            "{series} [{tmdb}]/{filename}",
            "{series} [tvdbid-{tmdb}]/{filename}",
            "{series} [tmdbid-{tmdb}/{filename}",
            "{series} [tmdbid-{tmdb:0000}]/{filename}",
        ] {
            let message = tv(source).unwrap_err().0;
            assert!(message.contains("[tmdbid-{tmdb}]"), "{source}: {message}");
        }
        assert!(
            tv("{series} {tmdb-{tmdb}/{filename}").is_err(),
            "the tag isn't closed"
        );
        assert!(tv("{series} {tmdb-{tmdb}}}/{filename}").is_err());
    }

    #[test]
    fn a_missing_id_leaves_its_tag_out() {
        let mut values = HashMap::from([
            ("series", "Lowland".to_string()),
            ("year", "2014".to_string()),
            ("imdb", "tt0000001".to_string()),
        ]);
        let render = |source: &str, values: &HashMap<&str, String>| {
            tv(source)
                .unwrap()
                .render_segments(0..1, values)
                .map(|mut s| s.remove(0))
        };
        let both = "{series} [tmdbid-{tmdb}] ({year}) {imdb-{imdb}}";
        assert_eq!(
            render(both, &values).unwrap(),
            "Lowland (2014) {imdb-tt0000001}"
        );
        assert_eq!(
            render("[tmdbid-{tmdb}] {series}", &values).unwrap(),
            "Lowland"
        );
        values.insert("tmdb", "42".into());
        assert_eq!(
            render(both, &values).unwrap(),
            "Lowland [tmdbid-42] (2014) {imdb-tt0000001}"
        );
        // A level that's only a tag would be a folder without a name.
        let t = tv("{series}/[tvdbid-{tvdb}]/{filename}").unwrap();
        assert!(t.render_segments(0..2, &values).is_err());
    }

    #[test]
    fn pieces_carry_roles_for_colouring() {
        let t = tv("{year}/{series}/Season {season:00}/{filename}").unwrap();
        let roles: Vec<TemplateRole> = t.pieces().iter().map(|p| p.role).collect();
        for role in &roles {
            assert_eq!(serde_json::to_value(role).unwrap(), role.as_str());
        }
        use TemplateRole::*;
        assert_eq!(
            roles,
            [
                Grouping, Separator, Item, Separator, Below, Separator, Below
            ]
        );
        assert_eq!(t.pieces()[4].text, "Season {season:00}");
    }

    #[test]
    fn renders_with_padding_and_safe_names() {
        let t =
            tv("{series}/Season {season:00}/{series} - S{season:00}E{episode:00} - {title}.{ext}")
                .unwrap();
        let values = HashMap::from([
            ("series", "Who: Again?".to_string()),
            ("season", "2".to_string()),
            ("episode", "5".to_string()),
            ("title", "Floodplain".to_string()),
            ("ext", "mkv".to_string()),
        ]);
        let parts = t.render_segments(0..3, &values).unwrap();
        assert_eq!(
            parts,
            [
                "Who- Again-",
                "Season 02",
                "Who- Again- - S02E05 - Floodplain.mkv"
            ]
        );
        let missing = t.render_segments(0..3, &HashMap::new()).unwrap_err();
        assert!(missing.0.contains("{series}"));
    }
}
