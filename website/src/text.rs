//! What people write, tidied up.

const TITLE: usize = 80;

/// Without control characters, with plain line breaks, and trimmed.
pub fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first line, shortened.
pub fn title(message: &str) -> String {
    let line = one_line(message.lines().next().unwrap_or_default());
    if line.chars().count() > TITLE {
        let start: String = line.chars().take(TITLE).collect();
        return format!("{}…", start.trim_end());
    }
    line
}
