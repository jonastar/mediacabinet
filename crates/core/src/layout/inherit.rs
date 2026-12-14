//! A folder's layout as it applies: its own, or its library's, part by part.

use super::LibraryKind;

/// A template split after its item folder: the levels up to and including it,
/// and those below, which may be empty.
pub fn split(template: &str, kind: LibraryKind) -> (String, String) {
    let template = template.trim().trim_matches('/');
    let token = format!("{{{}", kind.item_token());
    let levels: Vec<&str> = template.split('/').collect();
    match levels.iter().position(|l| l.contains(&token)) {
        Some(item) => (levels[..=item].join("/"), levels[item + 1..].join("/")),
        None => (template.to_string(), String::new()),
    }
}

pub fn join(top: &str, file: &str) -> String {
    if file.is_empty() {
        top.to_string()
    } else {
        format!("{top}/{file}")
    }
}

/// A root's stored layout: each part its own, or NULL for the library's.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StoredLayout {
    pub layout_top: Option<String>,
    pub layout_file: Option<String>,
    /// The library's; NULL is the default of its kind.
    pub library_template: Option<String>,
}

/// The columns of [`StoredLayout`], from `library_root r JOIN library l`.
pub const STORED_LAYOUT: &str =
    "r.layout_top, r.layout_file, l.layout_template AS library_template";

impl StoredLayout {
    pub fn inherits_top(&self) -> bool {
        self.layout_top.is_none()
    }

    pub fn inherits_file(&self) -> bool {
        self.layout_file.is_none()
    }

    /// The layout that applies.
    pub fn effective(&self, kind: LibraryKind) -> String {
        let library = split(
            self.library_template
                .as_deref()
                .unwrap_or(kind.default_template()),
            kind,
        );
        join(
            self.layout_top.as_deref().unwrap_or(&library.0),
            self.layout_file.as_deref().unwrap_or(&library.1),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_part_comes_from_where_it_says() {
        let mut stored = StoredLayout {
            layout_top: Some("{genre}/{movie}".into()),
            layout_file: Some("{movie}.{ext}".into()),
            library_template: Some("{movie} ({year})/{filename}".into()),
        };
        let kind = LibraryKind::Movies;
        assert_eq!(stored.effective(kind), "{genre}/{movie}/{movie}.{ext}");
        stored.layout_file = None;
        assert_eq!(stored.effective(kind), "{genre}/{movie}/{filename}");
        stored.layout_top = None;
        assert_eq!(stored.effective(kind), "{movie} ({year})/{filename}");
        stored.library_template = None;
        assert_eq!(stored.effective(kind), kind.default_template());
        // An empty file part is a layout without levels below the item folder.
        stored.layout_file = Some(String::new());
        assert_eq!(stored.effective(kind), "{movie} ({year})");
    }

    #[test]
    fn a_layout_without_levels_below_the_item_folder() {
        let parts = split("{letter}/{series}", LibraryKind::Tv);
        assert_eq!(parts, ("{letter}/{series}".into(), String::new()));
        assert_eq!(join(&parts.0, &parts.1), "{letter}/{series}");
    }
}
