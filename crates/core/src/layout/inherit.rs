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

/// A root's stored layout, and what it takes from its library.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct StoredLayout {
    pub layout_template: String,
    /// The library's; NULL is the default of its kind.
    pub library_template: Option<String>,
    pub inherit_top: bool,
    pub inherit_file: bool,
}

/// The columns of [`StoredLayout`], from `library_root r JOIN library l`.
pub const STORED_LAYOUT: &str =
    "r.layout_template, l.layout_template AS library_template, r.inherit_top, r.inherit_file";

impl StoredLayout {
    /// The layout that applies.
    pub fn effective(&self, kind: LibraryKind) -> String {
        if !self.inherit_top && !self.inherit_file {
            return self.layout_template.clone();
        }
        let own = split(&self.layout_template, kind);
        let library = split(
            self.library_template
                .as_deref()
                .unwrap_or(kind.default_template()),
            kind,
        );
        let top = if self.inherit_top {
            &library.0
        } else {
            &own.0
        };
        let file = if self.inherit_file {
            &library.1
        } else {
            &own.1
        };
        join(top, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_part_comes_from_where_it_says() {
        let mut stored = StoredLayout {
            layout_template: "{genre}/{movie}/{movie}.{ext}".into(),
            library_template: Some("{movie} ({year})/{filename}".into()),
            inherit_top: false,
            inherit_file: false,
        };
        let kind = LibraryKind::Movies;
        assert_eq!(stored.effective(kind), "{genre}/{movie}/{movie}.{ext}");
        stored.inherit_file = true;
        assert_eq!(stored.effective(kind), "{genre}/{movie}/{filename}");
        stored.inherit_top = true;
        assert_eq!(stored.effective(kind), "{movie} ({year})/{filename}");
        stored.library_template = None;
        assert_eq!(stored.effective(kind), kind.default_template());
    }

    #[test]
    fn a_layout_without_levels_below_the_item_folder() {
        let parts = split("{letter}/{series}", LibraryKind::Tv);
        assert_eq!(parts, ("{letter}/{series}".into(), String::new()));
        assert_eq!(join(&parts.0, &parts.1), "{letter}/{series}");
    }
}
