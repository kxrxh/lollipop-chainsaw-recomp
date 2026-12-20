use crate::{files, game, platform};
use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    sync::LazyLock,
};

pub struct Field {
    pub name: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub default: &'static str,
    pub choices: &'static [(&'static str, &'static str)],
}
include!("settings_fields.rs");

pub(crate) fn available(root: Option<&Path>, field: &str, value: &str) -> bool {
    let file = match field {
        "lollipop_language" => format!("Coalesced_{value}.bin"),
        "lollipop_voice_language" if value != "auto" => format!("voiceresource_LOC_{value}.xxx"),
        _ => return true,
    };
    root.is_some_and(|p| p.join("game/AshGame/CookedXbox360").join(file).is_file())
}

#[derive(Clone, Default)]
pub struct Settings {
    pub values: BTreeMap<String, String>,
    original: Option<String>,
}

fn assignment(line: &str) -> Result<Option<(String, String)>> {
    if line.trim().is_empty() || line.trim_start().starts_with('#') {
        return Ok(None);
    }
    static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^\s*([A-Za-z_]\w*)\s+=\s*(?:"((?:\\.|[^"\\])*)"|([^\s"]+))\s*$"#)
            .expect("constant settings regex")
    });
    let capture = PATTERN
        .captures(line)
        .context("The game settings profile is malformed. The original file was kept.")?;
    let mut name = capture[1].to_owned();
    let mut value = if let Some(quoted) = capture.get(2) {
        let mut result = String::new();
        let mut escaped = false;
        for c in quoted.as_str().chars() {
            if escaped {
                result.push(c);
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else {
                result.push(c);
            }
        }
        result
    } else {
        capture[3].to_owned()
    };
    if name == "lollipop_60fps" {
        ensure!(
            value == "true" || value == "false",
            "The legacy frame rate setting is invalid."
        );
        name = "lollipop_fps".into();
        value = if value == "true" { "60" } else { "30" }.into();
    }
    if name == "lollipop_fps" && (value == "90" || value == "120") {
        value = "60".into();
    }
    Ok(Some((name, value)))
}

fn legacy_deadzone(name: &str, value: &str) -> bool {
    matches!(
        name,
        "left_stick_deadzone_percentage" | "right_stick_deadzone_percentage"
    ) && !value.starts_with('+')
        && value.parse::<f64>().is_ok_and(|n| n > 0.99 && n <= 1.0)
}

fn validate(name: &str, value: &str) -> Result<()> {
    const RULES: &str = include_str!("../../src/settings/profile.txt");
    let mut fields = RULES.lines().map(str::split_ascii_whitespace);
    let rule = fields.find_map(|mut row| (row.next() == Some(name)).then_some(row));
    let valid = if let Some(mut row) = rule {
        match row.next() {
            Some("choice") => row.any(|choice| choice == value),
            Some("bool") => matches!(value, "true" | "false"),
            Some("int") => {
                !value.starts_with('+')
                    && value.parse::<i32>().is_ok_and(|n| {
                        let (lo, hi) = (row.next().unwrap(), row.next().unwrap());
                        (lo.parse().unwrap()..=hi.parse().unwrap()).contains(&n)
                    })
            }
            Some("float") => {
                !value.starts_with('+')
                    && value.parse::<f64>().is_ok_and(|n| {
                        let (lo, hi) = (row.next().unwrap(), row.next().unwrap());
                        (lo.parse().unwrap()..=hi.parse().unwrap()).contains(&n)
                    })
            }
            _ => false,
        }
    } else {
        name == "lollipop_gpu_backend" && matches!(value, "any" | "d3d12" | "vulkan")
    };
    ensure!(
        valid,
        "Unsupported game setting: {name} = {value}. The original file was kept."
    );
    Ok(())
}

impl Settings {
    pub fn parse(text: &str) -> Result<Self> {
        let mut stored = BTreeMap::new();
        for line in text.lines() {
            if let Some((name, mut value)) = assignment(line)? {
                if legacy_deadzone(&name, &value) {
                    value = "0.99".into();
                }
                if name == "resolution_scale" && value == "8" {
                    value = "7".into();
                }
                validate(&name, &value)?;
                ensure!(
                    stored.insert(name.clone(), value).is_none(),
                    "The game settings profile contains a duplicate setting: {name}"
                );
            }
        }
        let values = FIELDS
            .iter()
            .map(|field| {
                let value = if field.name == "window_size" {
                    format!(
                        "{}x{}",
                        stored.get("window_width").map_or("2560", String::as_str),
                        stored.get("window_height").map_or("1440", String::as_str)
                    )
                } else {
                    stored
                        .get(field.name)
                        .cloned()
                        .unwrap_or_else(|| field.default.into())
                };
                (field.name.into(), value)
            })
            .collect();
        Ok(Self {
            values,
            original: Some(text.into()),
        })
    }

    pub fn load(destination: &Path) -> Result<Self> {
        let path = destination.join("user/pc-settings.toml");
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut s = Self::parse("")?;
                s.original = None;
                Ok(s)
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn recommended(&mut self) {
        for field in FIELDS {
            if matches!(field.name, "lollipop_language" | "lollipop_voice_language") {
                continue;
            }
            self.values.insert(
                field.name.into(),
                if field.name == "swap_post_effect" {
                    "fxaa"
                } else {
                    field.default
                }
                .into(),
            );
        }
    }

    pub fn is_modified(&self) -> bool {
        self.values
            != Self::parse(self.original.as_deref().unwrap_or(""))
                .expect("Loaded settings were already validated")
                .values
    }

    pub fn render(&self) -> Result<String> {
        ensure!(
            self.values.len() == FIELDS.len()
                && FIELDS.iter().all(|f| self.values.contains_key(f.name)),
            "Choose valid graphics and display settings."
        );
        let mut edited = self.values.clone();
        let size = edited
            .remove("window_size")
            .context("Missing window resolution")?;
        let (width, height) = size
            .split_once('x')
            .context("Choose a valid window resolution.")?;
        edited.insert("window_width".into(), width.into());
        edited.insert("window_height".into(), height.into());
        for (name, value) in &edited {
            validate(name, value)?;
        }
        let original = self.original.as_deref().unwrap_or("");
        let newline = if original.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut output = String::new();
        let mut written = BTreeSet::new();
        for line in original.split_inclusive('\n') {
            if let Some((name, original_value)) = assignment(line)? {
                if name == "lollipop_gpu_backend" {
                    continue;
                }
                if legacy_deadzone(&name, &original_value) {
                    edited.insert(name.clone(), "0.99".into());
                }
                if let Some(value) = edited.get(&name) {
                    output.push_str(&format!("{name} = \"{value}\""));
                    if line.ends_with('\n') {
                        output.push_str(newline);
                    }
                    written.insert(name);
                    continue;
                }
            }
            output.push_str(line);
        }
        for (name, value) in edited {
            if written.contains(&name) {
                continue;
            }
            if !output.is_empty() && !output.ends_with('\n') {
                output.push_str(newline);
            }
            output.push_str(&format!("{name} = \"{value}\"{newline}"));
        }
        Ok(output)
    }

    pub fn save(&self, destination: &Path, executable: &Path) -> Result<()> {
        ensure!(
            game::ready(destination) || game::can_update(destination),
            "Locate an installed game before saving settings."
        );
        let _lock = files::lock_installation(destination)?;
        platform::check_closed(destination, executable)?;
        let path = destination.join("user/pc-settings.toml");
        let current = match fs::read_to_string(&path) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        if current != self.original {
            bail!("The game settings changed outside this page. Reload them before saving.");
        }
        files::atomic_write(&path, self.render()?.as_bytes())
    }
}
