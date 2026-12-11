use super::{DARNER_SECTION, KEYBOARD_SECTION, LAUNCH_SECTION, STARTUP_SECTION, settings_header};

/// A parsed settings document that retains comments and layout when edited.
#[derive(Clone, Default)]
pub struct Ini {
    lines: Vec<Line>,
}

#[derive(Clone)]
struct Line {
    text: String,
    kind: Kind,
}

#[derive(Clone)]
enum Kind {
    Section(String),
    Entry { key: String, raw: String },
    Comment,
    Invalid,
}

impl Line {
    fn parse(text: &str) -> Self {
        let trimmed = text.trim();
        let kind = if let Some(name) = settings_header(trimmed) {
            Kind::Section(name.to_owned())
        } else if trimmed.is_empty() || trimmed.starts_with(['#', ';']) {
            Kind::Comment
        } else if !trimmed.starts_with('[')
            && let Some((key, raw)) = trimmed.split_once('=')
        {
            Kind::Entry {
                key: key.trim().to_owned(),
                raw: raw.trim().to_owned(),
            }
        } else {
            Kind::Invalid
        };
        Self {
            text: text.to_owned(),
            kind,
        }
    }
}

pub struct Entry<'a> {
    pub line: usize,
    pub key: &'a str,
    pub raw: &'a str,
    pub section: &'a str,
}

impl<'a> Entry<'a> {
    pub fn value(&self) -> &'a str {
        self.raw.split([';', '#']).next().unwrap_or("").trim()
    }
}

pub fn is_menu_section(name: &str) -> bool {
    ![
        LAUNCH_SECTION,
        STARTUP_SECTION,
        KEYBOARD_SECTION,
        DARNER_SECTION,
    ]
    .iter()
    .any(|section| name.eq_ignore_ascii_case(section))
}

impl Ini {
    pub fn parse(text: &str) -> Self {
        Self {
            lines: text
                .trim_start_matches('\u{feff}')
                .lines()
                .map(Line::parse)
                .collect(),
        }
    }

    fn lines_with_sections(&self) -> impl Iterator<Item = (usize, &Line, &str)> {
        let mut section = "";
        self.lines.iter().enumerate().map(move |(index, line)| {
            if let Kind::Section(name) = &line.kind {
                section = name;
            }
            (index, line, section)
        })
    }

    pub fn invalid_menu_lines(&self) -> impl Iterator<Item = usize> + '_ {
        self.lines_with_sections().filter_map(|(i, line, section)| {
            (is_menu_section(section) && matches!(line.kind, Kind::Invalid)).then_some(i + 1)
        })
    }

    pub fn entries(&self) -> impl Iterator<Item = Entry<'_>> {
        self.lines_with_sections().filter_map(|(i, line, section)| {
            if let Kind::Entry { key, raw } = &line.kind {
                Some(Entry {
                    line: i + 1,
                    key,
                    raw,
                    section,
                })
            } else {
                None
            }
        })
    }

    /// Binding readers use their own value syntax and diagnostics.
    pub fn section_text(&self, name: &str) -> Option<String> {
        let mut text = None;
        for (_, line, section) in self.lines_with_sections() {
            if section.eq_ignore_ascii_case(name) {
                let text = text.get_or_insert_with(String::new);
                if !matches!(line.kind, Kind::Section(_)) {
                    text.push_str(&line.text);
                    text.push('\n');
                }
            }
        }
        text
    }

    /// Older menu sections also count when replacing a saved menu setting.
    pub fn set_menu(&mut self, section: &str, key: &str, value: &str) {
        self.update(section, key, value, is_menu_section);
    }

    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        self.update(section, key, value, |name| {
            name.eq_ignore_ascii_case(section)
        });
    }

    fn update(&mut self, section: &str, key: &str, value: &str, matches: impl Fn(&str) -> bool) {
        let entry = Line::parse(&format!("{key} = {value}"));
        let existing = self
            .entries()
            .filter(|entry| matches(entry.section) && entry.key.eq_ignore_ascii_case(key))
            .map(|entry| entry.line - 1)
            .last();
        if let Some(i) = existing {
            self.lines[i] = entry;
        } else if let Some(start) = self.lines.iter().rposition(
            |line| matches!(&line.kind, Kind::Section(name) if name.eq_ignore_ascii_case(section)),
        ) {
            let after = self.lines[start + 1..]
                .iter()
                .take_while(|line| !matches!(line.kind, Kind::Section(_)))
                .enumerate()
                .filter(|(_, line)| matches!(line.kind, Kind::Entry { .. }))
                .map(|(i, _)| start + 1 + i)
                .last()
                .unwrap_or(start);
            self.lines.insert(after + 1, entry);
        } else {
            if !self.lines.is_empty() {
                self.lines.push(Line::parse(""));
            }
            self.lines.push(Line::parse(&format!("[{section}]")));
            self.lines.push(entry);
        }
    }

    pub fn text(&self) -> String {
        let mut text = String::new();
        for line in &self.lines {
            text.push_str(&line.text);
            text.push('\n');
        }
        text
    }
}
