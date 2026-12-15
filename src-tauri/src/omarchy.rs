use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
use tauri::window::Color;

/// Primary colors read from an Omarchy theme (`colors.toml` or `alacritty.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OmarchyPalette {
    pub background: String,
    pub foreground: String,
    pub accent: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub red: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub green: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yellow: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub magenta: Option<String>,
}

/// Normalizes `#rgb`, `#rrggbb`, `#rrggbbaa`, or `0x...` into lowercase `#rrggbb`.
pub fn normalize_hex(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
    let body = trimmed
        .strip_prefix('#')
        .or_else(|| trimmed.strip_prefix("0x"))
        .or_else(|| trimmed.strip_prefix("0X"))?;
    if (body.len() == 6 || body.len() == 8) && body.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(format!("#{}", body[..6].to_ascii_lowercase()));
    }
    if body.len() == 3 && body.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut expanded = String::with_capacity(7);
        expanded.push('#');
        for ch in body.chars() {
            let lower = ch.to_ascii_lowercase();
            expanded.push(lower);
            expanded.push(lower);
        }
        return Some(expanded);
    }
    None
}

pub fn hex_to_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let norm = normalize_hex(hex)?;
    let r = u8::from_str_radix(&norm[1..3], 16).ok()?;
    let g = u8::from_str_radix(&norm[3..5], 16).ok()?;
    let b = u8::from_str_radix(&norm[5..7], 16).ok()?;
    Some((r, g, b))
}

pub fn hex_to_color(hex: &str) -> Option<Color> {
    let (r, g, b) = hex_to_rgb(hex)?;
    Some(Color(r, g, b, 255))
}

pub fn is_light_hex(hex: &str) -> bool {
    let Some((r, g, b)) = hex_to_rgb(hex) else {
        return false;
    };
    let lum = 0.2126 * (r as f64 / 255.0)
        + 0.7152 * (g as f64 / 255.0)
        + 0.0722 * (b as f64 / 255.0);
    lum > 0.55
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '#' if !in_single && !in_double => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn parse_flat_toml_sections(text: &str) -> HashMap<String, String> {
    let mut section = String::new();
    let mut map = HashMap::new();
    for raw_line in text.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let full_key = if section.is_empty() {
            key
        } else {
            format!("{section}.{key}")
        };
        let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
        map.insert(full_key, val);
    }
    map
}

/// Parses an Omarchy `colors.toml` file.
pub fn parse_colors_toml(text: &str) -> Option<OmarchyPalette> {
    let map = parse_flat_toml_sections(text);
    let get = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| map.get(*k).and_then(|v| normalize_hex(v)))
    };
    let background = get(&["background", "colors.primary.background"])?;
    let foreground = get(&["foreground", "colors.primary.foreground"])?;
    let accent = get(&["accent", "color4", "color12", "palette.blue", "colors.normal.blue"])
        .unwrap_or_else(|| foreground.clone());
    let red = get(&["color1", "color9", "palette.red", "colors.normal.red"]);
    let green = get(&["color2", "color10", "palette.green", "colors.normal.green"]);
    let yellow = get(&["color3", "color11", "palette.yellow", "colors.normal.yellow"]);
    let magenta = get(&["color5", "color13", "palette.magenta", "colors.normal.magenta"]);
    Some(OmarchyPalette {
        background,
        foreground,
        accent,
        red,
        green,
        yellow,
        magenta,
    })
}

/// Parses an Omarchy `alacritty.toml` fallback when `colors.toml` is absent.
pub fn parse_alacritty_toml(text: &str) -> Option<OmarchyPalette> {
    let map = parse_flat_toml_sections(text);
    let get = |key: &str| map.get(key).and_then(|v| normalize_hex(v));
    let background = get("colors.primary.background")?;
    let foreground = get("colors.primary.foreground")?;
    let accent = get("colors.normal.blue")
        .or_else(|| get("colors.normal.cyan"))
        .or_else(|| get("colors.normal.magenta"))
        .unwrap_or_else(|| foreground.clone());
    let red = get("colors.normal.red");
    let green = get("colors.normal.green");
    let yellow = get("colors.normal.yellow");
    let magenta = get("colors.normal.magenta");
    Some(OmarchyPalette {
        background,
        foreground,
        accent,
        red,
        green,
        yellow,
        magenta,
    })
}

/// Loads a palette from a single Omarchy theme directory (`colors.toml`, then `alacritty.toml`).
pub fn load_palette_from_dir(dir: &Path) -> Option<OmarchyPalette> {
    let colors_path = dir.join("colors.toml");
    if let Ok(text) = fs::read_to_string(&colors_path) {
        if let Some(palette) = parse_colors_toml(&text) {
            return Some(palette);
        }
    }
    let alacritty_path = dir.join("alacritty.toml");
    if let Ok(text) = fs::read_to_string(&alacritty_path) {
        if let Some(palette) = parse_alacritty_toml(&text) {
            return Some(palette);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn candidate_theme_dirs() -> Vec<PathBuf> {
    let mut dirs_list = Vec::new();
    if let Some(config) = dirs::config_dir() {
        dirs_list.push(config.join("omarchy").join("current").join("theme"));
    }
    if let Some(state) = dirs::state_dir() {
        dirs_list.push(state.join("omarchy").join("current").join("theme"));
    } else if let Some(home) = dirs::home_dir() {
        dirs_list.push(
            home.join(".local")
                .join("state")
                .join("omarchy")
                .join("current")
                .join("theme"),
        );
    }
    dirs_list
}

/// Returns existing Omarchy directories to watch with `inotify` for live theme switches.
/// Watching the `current` parent catches symlink swaps (`omarchy-theme-set`), while
/// watching the resolved `theme` directory catches in-place `colors.toml` edits.
#[cfg(target_os = "linux")]
pub fn watch_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for theme_dir in candidate_theme_dirs() {
        if let Some(current_dir) = theme_dir.parent() {
            if current_dir.is_dir() && !out.iter().any(|p| p == current_dir) {
                out.push(current_dir.to_path_buf());
            } else if let Some(omarchy_dir) = current_dir.parent() {
                if omarchy_dir.is_dir() && !out.iter().any(|p| p == omarchy_dir) {
                    out.push(omarchy_dir.to_path_buf());
                }
            }
        }
        if theme_dir.is_dir() {
            let resolved = fs::canonicalize(&theme_dir).unwrap_or(theme_dir);
            if !out.iter().any(|p| p == &resolved) {
                out.push(resolved);
            }
        }
    }
    out
}

/// Returns the active Omarchy theme palette on Linux, or `None` when not present.
pub fn load_current_palette() -> Option<OmarchyPalette> {
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
    #[cfg(target_os = "linux")]
    {
        for dir in candidate_theme_dirs() {
            if let Some(palette) = load_palette_from_dir(&dir) {
                return Some(palette);
            }
        }
        None
    }
}

pub fn is_available() -> bool {
    load_current_palette().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn parses_colors_toml_with_comments_and_quotes() {
        let toml = r##"
            # Tokyo Night
            accent = "#7aa2f7ff" # 8-digit hex with alpha
            background = "#1a1b26"
            foreground = '#c0caf5'
            color1 = "#f7768e"
            color2 = "#9ece6a"
            color3 = "#e0af68"
            color5 = "#bb9af7"
        "##;
        let palette = parse_colors_toml(toml).expect("valid colors.toml");
        assert_eq!(palette.background, "#1a1b26");
        assert_eq!(palette.foreground, "#c0caf5");
        assert_eq!(palette.accent, "#7aa2f7");
        assert_eq!(palette.red.as_deref(), Some("#f7768e"));
        assert_eq!(palette.green.as_deref(), Some("#9ece6a"));
        assert_eq!(palette.yellow.as_deref(), Some("#e0af68"));
        assert_eq!(palette.magenta.as_deref(), Some("#bb9af7"));
        assert!(!is_light_hex(&palette.background));
    }

    #[test]
    fn parses_alacritty_toml_fallback_and_0x_hex() {
        let toml = r##"
            [colors.primary]
            background = "0xEFF1F5"
            foreground = "0x4C4F69"

            [colors.normal]
            red = "0xD20F39"
            yellow = "0xDF8E1D"
            blue = "0x1E66F5"
            magenta = "0x8839EF"
        "##;
        let palette = parse_alacritty_toml(toml).expect("valid alacritty.toml");
        assert_eq!(palette.background, "#eff1f5");
        assert_eq!(palette.foreground, "#4c4f69");
        assert_eq!(palette.accent, "#1e66f5");
        assert!(is_light_hex(&palette.background));
    }

    #[test]
    fn loads_palette_from_dir_preferring_colors_toml() {
        let tmp = TempDir::new().unwrap();
        fs::write(
            tmp.path().join("alacritty.toml"),
            "[colors.primary]\nbackground = \"#111111\"\nforeground = \"#eeeeee\"\n",
        )
        .unwrap();
        let fallback = load_palette_from_dir(tmp.path()).unwrap();
        assert_eq!(fallback.background, "#111111");

        fs::write(
            tmp.path().join("colors.toml"),
            "background = \"#222222\"\nforeground = \"#ffffff\"\naccent = \"#88aaff\"\n",
        )
        .unwrap();
        let primary = load_palette_from_dir(tmp.path()).unwrap();
        assert_eq!(primary.background, "#222222");
        assert_eq!(primary.accent, "#88aaff");
    }
}
