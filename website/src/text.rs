//! What people write, made safe to put in an issue.

const TITLE: usize = 80;
/// Code blocks don't wrap on GitHub, so long lines are wrapped here.
const WRAP: usize = 100;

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

/// A space that takes no room keeps `@name` from being a mention.
pub fn no_mentions(text: &str) -> String {
    text.replace('@', "@\u{200b}")
}

/// In a code block, so nothing people write becomes a mention, a link to
/// another issue, an image or HTML.
pub fn fenced(text: &str) -> String {
    let longest = text
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}text\n{text}\n{fence}")
}

/// Breaks long lines between words. Lines that fit are left alone.
pub fn wrap(text: &str) -> String {
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.chars().count() <= WRAP {
            lines.push(line.to_string());
            continue;
        }
        let mut current = String::new();
        for word in line.split(' ') {
            if !current.is_empty() && current.chars().count() + 1 + word.chars().count() > WRAP {
                lines.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current += word;
        }
        lines.push(current);
    }
    lines.join("\n")
}
