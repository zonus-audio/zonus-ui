//! Themes as data: a JSON file names a base theme and overrides some of its tokens.
//!
//! ```json
//! {
//!   "name": "Paper",
//!   "base": "neutral",
//!   "colours": { "panel": "#f2f3f5", "field.selection": "#2f87d880" },
//!   "metrics": { "button.radius": 2 },
//!   "text": { "text.body": { "colour": "#202226" } }
//! }
//! ```
//!
//! A colour is `#RRGGBB` or `#RRGGBBAA`; a metric a number (logical pixels, or seconds for a
//! duration); a text style any of `size`, `weight`, `colour`, `line_height` and
//! `tabular_figures` (true or false), the rest taken
//! from the base's style of that token (or of its plain token, for a state the base lacks).
//!
//! What a file gets wrong (a bad value, an unknown section, an unknown base) falls back to the
//! base, token by token, and comes back as a `ThemeIssue`; a file that is not a JSON object is
//! refused. No base, or an unknown one, is the set's default theme, so a loaded theme always has
//! every token its base has. `ThemeSet` holds the built-in themes and the user's; a user's file
//! cannot replace a built-in one.

use std::fmt;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::contrast::{ContrastPair, check_contrast, toolkit_contrast_pairs};
use crate::display::Colour;
use crate::text::TextStyle;
use crate::theme::Theme;

/// Something a theme file got wrong, and what was used instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeIssue {
    /// The token, section or field: `panel`, `text.body.weight`, `base`.
    pub token: String,
    pub problem: String,
}

impl fmt::Display for ThemeIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.token, self.problem)
    }
}

/// A user theme file that was loaded: its theme's name and what it got wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub name: String,
    pub issues: Vec<ThemeIssue>,
}

/// The themes an app offers: its built-in ones, the first being the default, then the user's;
/// and the contrast pairs a theme of the set is checked for, the toolkit's and the app's.
#[derive(Debug, Clone)]
pub struct ThemeSet {
    themes: Vec<Theme>,
    built_in: usize,
    pairs: Vec<ContrastPair>,
}

impl ThemeSet {
    pub fn new(default: Theme) -> Self {
        Self {
            themes: vec![default],
            built_in: 1,
            pairs: toolkit_contrast_pairs(),
        }
    }

    /// The app's own pairs, checked beside the toolkit's.
    pub fn add_contrast_pairs(&mut self, pairs: impl IntoIterator<Item = ContrastPair>) {
        self.pairs.extend(pairs);
    }

    pub fn contrast_pairs(&self) -> &[ContrastPair] {
        &self.pairs
    }

    /// The pairs `theme` fails: what a test asserts empty for a built-in theme.
    pub fn check(&self, theme: &Theme) -> Vec<crate::contrast::ContrastFailure> {
        check_contrast(theme, &self.pairs)
    }

    /// Adds a built-in theme, which user themes may build on and cannot replace.
    pub fn add_built_in(&mut self, theme: Theme) {
        if let Some(i) = self.position(&theme.name) {
            self.themes[i] = theme;
        } else {
            self.themes.insert(self.built_in, theme);
            self.built_in += 1;
        }
    }

    pub fn default_theme(&self) -> &Theme {
        &self.themes[0]
    }

    pub fn get(&self, name: &str) -> Option<&Theme> {
        self.themes.iter().find(|t| t.name == name)
    }

    /// The built-in themes, then the user's, in the order they were added.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.themes.iter().map(|t| t.name.as_str())
    }

    pub fn is_built_in(&self, name: &str) -> bool {
        self.position(name).is_some_and(|i| i < self.built_in)
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.themes.iter().position(|t| t.name == name)
    }

    /// Reads a theme file's text, building on a theme of this set. `name` is used when the file
    /// names none (its file name, say). `Err` when it is not a theme file at all.
    pub fn parse(&self, json: &str, name: &str) -> Result<(Theme, Vec<ThemeIssue>), String> {
        let value: Value = serde_json::from_str(json).map_err(|e| format!("not JSON: {e}"))?;
        let Value::Object(file) = value else {
            return Err("not a JSON object".into());
        };
        let mut issues = Vec::new();
        let mut issue = |token: &str, problem: String| {
            issues.push(ThemeIssue {
                token: token.to_owned(),
                problem,
            })
        };
        let base = match file.get("base") {
            None => self.default_theme(),
            Some(Value::String(b)) => self.get(b).unwrap_or_else(|| {
                issue(
                    "base",
                    format!("no theme {b:?}; built on {:?}", self.default_theme().name),
                );
                self.default_theme()
            }),
            Some(v) => {
                issue("base", format!("{v} is not a theme's name"));
                self.default_theme()
            }
        };
        let mut theme = base.clone();
        // A file's variants are its own: a light theme on a dark base would otherwise show its
        // floating windows in the base's dark values. A file that names none has none.
        theme.variants.clear();
        theme.name = match file.get("name") {
            Some(Value::String(n)) if !n.trim().is_empty() => n.clone(),
            None => name.to_owned(),
            Some(v) => {
                issue("name", format!("{v} is not a name; named {name:?}"));
                name.to_owned()
            }
        };
        for (section, value) in &file {
            match section.as_str() {
                "name" | "base" | "variants" => {}
                "colours" | "metrics" | "text" => {
                    let from = theme.clone();
                    tokens_into(&mut theme, &from, section, value, &mut issue);
                }
                _ => issue(section, "not a section of a theme; ignored".into()),
            }
        }
        // After the theme's own tokens: a variant's partial text style builds on them.
        match file.get("variants") {
            None => {}
            Some(Value::Object(variants)) => {
                for (name, sections) in variants {
                    let Value::Object(sections) = sections else {
                        issue(name, "a variant is an object of sections; ignored".into());
                        continue;
                    };
                    let from = theme.variant(name);
                    let mut v = theme.variants.remove(name).unwrap_or_default();
                    for (section, value) in sections {
                        match section.as_str() {
                            "colours" | "metrics" | "text" => {
                                tokens_into(&mut v, &from, section, value, &mut issue)
                            }
                            _ => issue(section, "not a section of a variant; ignored".into()),
                        }
                    }
                    theme.variants.insert(name.clone(), v);
                }
            }
            Some(_) => issue("variants", "not an object; ignored".into()),
        }
        Ok((theme, issues))
    }

    /// Reads a user theme file and adds it, replacing a user theme of the same name. Its issues,
    /// the pairs it fails among them (`ink on layer`), or why it was refused. A theme that fails
    /// a contrast pair is loaded all the same: the warning is the user's to weigh.
    pub fn load_file(&mut self, path: &Path) -> Result<Loaded, String> {
        let json = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (theme, mut issues) = self.parse(&json, &stem)?;
        issues.extend(self.check(&theme).into_iter().map(|f| ThemeIssue {
            token: f.pair.name(),
            problem: format!("{:.2}:1, needs {}:1", f.ratio, f.pair.minimum),
        }));
        if self.is_built_in(&theme.name) {
            return Err(format!(
                "{:?} is a built-in theme; name the file's theme otherwise",
                theme.name
            ));
        }
        let name = theme.name.clone();
        match self.position(&name) {
            Some(i) => self.themes[i] = theme,
            None => self.themes.push(theme),
        }
        Ok(Loaded { name, issues })
    }

    /// Loads every `*.json` file of `dir`, in file-name order, so a theme can build on one whose
    /// file sorts before it. A folder that cannot be read loads nothing.
    pub fn load_dir(&mut self, dir: &Path) -> Vec<(PathBuf, Result<Loaded, String>)> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json") && p.is_file())
            .collect();
        files.sort();
        files
            .into_iter()
            .map(|p| {
                let r = self.load_file(&p);
                (p, r)
            })
            .collect()
    }
}

/// A section's tokens (`colours`, `metrics` or `text`) into `into`, a partial text style built on
/// `from`'s. What is wrong is reported and left out.
fn tokens_into(
    into: &mut Theme,
    from: &Theme,
    section: &str,
    value: &Value,
    issue: &mut impl FnMut(&str, String),
) {
    let Value::Object(entries) = value else {
        issue(section, "not an object; ignored".into());
        return;
    };
    for (token, v) in entries {
        let result = match section {
            "colours" => colour(v).map(|c| {
                into.colours.insert(token.clone(), c);
            }),
            "metrics" => number(v).map(|m| {
                into.metrics.insert(token.clone(), m);
            }),
            _ => text(from, token, v, &mut *issue).map(|t| {
                into.text.insert(token.clone(), t);
            }),
        };
        if let Err(problem) = result {
            issue(token, format!("{problem}; the base's value is kept"));
        }
    }
}

fn colour(v: &Value) -> Result<Colour, String> {
    let Value::String(s) = v else {
        return Err(format!("{v} is not a colour (#RRGGBB or #RRGGBBAA)"));
    };
    let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
    let n = u32::from_str_radix(hex, 16).ok().filter(|_| hex.is_ascii());
    match (hex.len(), n) {
        (6, Some(n)) => Ok(Colour::rgb(n)),
        (8, Some(n)) => Ok(Colour::rgba(n)),
        _ => Err(format!("{s:?} is not a colour (#RRGGBB or #RRGGBBAA)")),
    }
}

fn number(v: &Value) -> Result<f32, String> {
    v.as_f64()
        .map(|n| n as f32)
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("{v} is not a number"))
}

/// A text style over the base's style of `token`; a bad field is reported and keeps the base's.
fn text(
    base: &Theme,
    token: &str,
    v: &Value,
    issue: &mut impl FnMut(&str, String),
) -> Result<TextStyle, String> {
    let Value::Object(fields) = v else {
        return Err(format!("{v} is not a text style"));
    };
    let plain = token.split(':').next().unwrap_or(token);
    let mut style = base
        .text
        .get(token)
        .or_else(|| base.text.get(plain))
        .cloned()
        .unwrap_or_default();
    for (field, v) in fields {
        let name = format!("{token}.{field}");
        let result = match field.as_str() {
            "size" => number(v).map(|n| style.size = n),
            "weight" => number(v).map(|n| style.weight = n),
            "line_height" => number(v).map(|n| style.line_height = n),
            "tabular_figures" => match v {
                Value::Bool(b) => {
                    style.tabular_figures = *b;
                    Ok(())
                }
                _ => Err(format!("{v} is not true or false")),
            },
            "colour" => colour(v).map(|c| style.colour = c),
            _ => Err("not a field of a text style".into()),
        };
        if let Err(problem) = result {
            issue(&name, format!("{problem}; the base's value is kept"));
        }
    }
    Ok(style)
}

impl Theme {
    /// The theme as a theme file of every token, in name order: what a user theme starts from.
    pub fn to_json(&self) -> String {
        fn sorted<T>(map: &std::collections::HashMap<String, T>, f: impl Fn(&T) -> Value) -> Value {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            Value::Object(keys.into_iter().map(|k| (k.clone(), f(&map[k]))).collect())
        }
        let hex = |c: &Colour| {
            let s = if c.alpha() == 0xff {
                format!("#{:06x}", c.0 >> 8)
            } else {
                format!("#{:08x}", c.0)
            };
            Value::String(s)
        };
        // The shortest decimal that reads back as the same f32: 0.6, not 0.6000000238418579.
        let num = |n: f32| {
            n.to_string()
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map_or(Value::Null, Value::Number)
        };
        let mut file = Map::new();
        file.insert("name".into(), Value::String(self.name.clone()));
        file.insert("colours".into(), sorted(&self.colours, hex));
        file.insert("metrics".into(), sorted(&self.metrics, |m| num(*m)));
        let text_value = |t: &crate::text::TextStyle| {
            let mut s = Map::new();
            s.insert("size".into(), num(t.size));
            s.insert("weight".into(), num(t.weight));
            s.insert("colour".into(), hex(&t.colour));
            s.insert("line_height".into(), num(t.line_height));
            if t.tabular_figures {
                s.insert("tabular_figures".into(), Value::Bool(true));
            }
            Value::Object(s)
        };
        file.insert("text".into(), sorted(&self.text, text_value));
        if !self.variants.is_empty() {
            let variants = self
                .variants
                .iter()
                .map(|(name, v)| {
                    let mut m = Map::new();
                    for (section, value) in [
                        ("colours", sorted(&v.colours, hex)),
                        ("metrics", sorted(&v.metrics, |x| num(*x))),
                        ("text", sorted(&v.text, text_value)),
                    ] {
                        if value.as_object().is_some_and(|o| !o.is_empty()) {
                            m.insert(section.into(), value);
                        }
                    }
                    (name.clone(), Value::Object(m))
                })
                .collect();
            file.insert("variants".into(), Value::Object(variants));
        }
        serde_json::to_string_pretty(&Value::Object(file)).unwrap_or_default()
    }
}
