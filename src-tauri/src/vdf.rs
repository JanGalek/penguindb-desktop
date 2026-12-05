//! Minimal reader/writer for Valve's text KeyValues format (used by Steam's localconfig.vdf).

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Value(String),
    Object(Vec<(String, Node)>),
}

struct Parser<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl Parser<'_> {
    fn skip_space(&mut self) {
        loop {
            match self.chars.peek() {
                Some(c) if c.is_whitespace() => {
                    self.chars.next();
                }
                Some('/') => while !matches!(self.chars.next(), Some('\n') | None) {},
                _ => break,
            }
        }
    }

    fn string(&mut self) -> Result<Option<String>, String> {
        self.skip_space();
        match self.chars.peek() {
            Some('"') => {
                self.chars.next();
                let mut out = String::new();
                loop {
                    match self.chars.next().ok_or("Unterminated string")? {
                        '"' => return Ok(Some(out)),
                        '\\' => match self.chars.next().ok_or("Unterminated string")? {
                            'n' => out.push('\n'),
                            't' => out.push('\t'),
                            other => out.push(other),
                        },
                        c => out.push(c),
                    }
                }
            }
            Some('{') | Some('}') | None => Ok(None),
            Some(_) => {
                let mut out = String::new();
                while let Some(&c) = self.chars.peek() {
                    if c.is_whitespace() || c == '{' || c == '}' {
                        break;
                    }
                    out.push(c);
                    self.chars.next();
                }
                Ok(Some(out))
            }
        }
    }

    fn object(&mut self, top: bool) -> Result<Vec<(String, Node)>, String> {
        let mut items = Vec::new();
        loop {
            let Some(key) = self.string()? else {
                self.skip_space();
                return match self.chars.next() {
                    Some('}') if !top => Ok(items),
                    None if top => Ok(items),
                    _ => Err("Unbalanced braces".into()),
                };
            };
            self.skip_space();
            if self.chars.peek() == Some(&'{') {
                self.chars.next();
                items.push((key, Node::Object(self.object(false)?)));
            } else {
                let value = self.string()?.ok_or("Missing value")?;
                items.push((key, Node::Value(value)));
            }
        }
    }
}

pub fn parse(text: &str) -> Result<Vec<(String, Node)>, String> {
    Parser {
        chars: text.chars().peekable(),
    }
    .object(true)
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}

fn write_items(items: &[(String, Node)], depth: usize, out: &mut String) {
    let pad = "\t".repeat(depth);
    for (key, node) in items {
        match node {
            Node::Value(v) => {
                out.push_str(&format!("{pad}\"{}\"\t\t\"{}\"\n", escape(key), escape(v)))
            }
            Node::Object(children) => {
                out.push_str(&format!("{pad}\"{}\"\n{pad}{{\n", escape(key)));
                write_items(children, depth + 1, out);
                out.push_str(&format!("{pad}}}\n"));
            }
        }
    }
}

pub fn serialize(items: &[(String, Node)]) -> String {
    let mut out = String::new();
    write_items(items, 0, &mut out);
    out
}

/// Returns the child object named `key` (case-insensitive), creating it when missing.
pub fn child<'a>(
    items: &'a mut Vec<(String, Node)>,
    key: &str,
) -> Result<&'a mut Vec<(String, Node)>, String> {
    let at = match items.iter().position(|(k, _)| k.eq_ignore_ascii_case(key)) {
        Some(i) => i,
        None => {
            items.push((key.to_string(), Node::Object(vec![])));
            items.len() - 1
        }
    };
    match &mut items[at].1 {
        Node::Object(children) => Ok(children),
        Node::Value(_) => Err(format!("Unexpected value for \"{key}\"")),
    }
}

/// Sets `key` to `value`, or removes it when `value` is empty.
pub fn set_value(items: &mut Vec<(String, Node)>, key: &str, value: &str) {
    let at = items.iter().position(|(k, _)| k.eq_ignore_ascii_case(key));
    match (at, value.is_empty()) {
        (Some(i), true) => {
            items.remove(i);
        }
        (Some(i), false) => items[i].1 = Node::Value(value.to_string()),
        (None, false) => items.push((key.to_string(), Node::Value(value.to_string()))),
        (None, true) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_edits() {
        let text = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"480\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"old \\\"q\\\"\"\n\t\t\t\t\t\t\"Playtime\"\t\t\"5\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n";
        let mut tree = parse(text).unwrap();
        assert_eq!(serialize(&tree), text);
        let root = child(&mut tree, "UserLocalConfigStore").unwrap();
        let apps = child(
            child(
                child(child(root, "Software").unwrap(), "valve").unwrap(),
                "steam",
            )
            .unwrap(),
            "apps",
        )
        .unwrap();
        let app = child(apps, "480").unwrap();
        set_value(app, "LaunchOptions", "gamemoderun %command%");
        let out = serialize(&tree);
        assert!(out.contains("\"LaunchOptions\"\t\t\"gamemoderun %command%\""));
        assert!(out.contains("\"Playtime\""));
        let reparsed = parse(&out).unwrap();
        assert_eq!(reparsed, tree);
    }

    #[test]
    fn rejects_unbalanced() {
        assert!(parse("\"a\" { \"b\" \"c\"").is_err());
    }

    #[test]
    #[ignore = "reads this machine's Steam configuration"]
    fn parses_local_steam_config() {
        let root = crate::launchers::find_steam().expect("steam").0;
        for user in std::fs::read_dir(root.join("userdata")).unwrap().flatten() {
            let Ok(text) = std::fs::read_to_string(user.path().join("config/localconfig.vdf"))
            else {
                continue;
            };
            let tree = parse(&text).unwrap();
            let again = parse(&serialize(&tree)).unwrap();
            assert_eq!(tree, again);
            println!("{} ok ({} bytes)", user.path().display(), text.len());
        }
    }
}
