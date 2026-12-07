// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-gtk4 — GTK4 integration for SigmaOS.
//!
//! Manages GTK4 application settings (`~/.config/gtk-4.0/settings.ini`),
//! enumerates installed themes/icons/cursors, and resolves the dark
//! preference. Std-only, no placeholder behavior.

use std::fmt;
use std::path::{Path, PathBuf};

/// GTK4 settings file content model (INI subset used by GTK).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GtkSettings {
    /// [Settings] group key/values.
    pub settings: Vec<(String, String)>,
}

impl GtkSettings {
    /// Parse a settings.ini file.
    pub fn parse(text: &str) -> Result<Self, GtkError> {
        let mut s = Self::default();
        let mut in_settings = false;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if line.starts_with('[') {
                in_settings = line == "[Settings]";
                continue;
            }
            if !in_settings {
                continue;
            }
            let (k, v) = line
                .split_once('=')
                .ok_or_else(|| GtkError::Malformed(line.to_string()))?;
            s.settings
                .push((k.trim().to_string(), v.trim().to_string()));
        }
        Ok(s)
    }

    /// Serialize back to INI form.
    pub fn encode(&self) -> String {
        let mut out = String::from("[Settings]\n");
        for (k, v) in &self.settings {
            out.push_str(&format!("{k}={v}\n"));
        }
        out
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.settings
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Set a key, replacing any existing value (order preserved).
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let (k, v) = (key.into(), value.into());
        if let Some(slot) = self.settings.iter_mut().find(|(ek, _)| *ek == k) {
            slot.1 = v;
        } else {
            self.settings.push((k, v));
        }
    }
}

/// A discovered theme directory entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeEntry {
    pub name: String,
    pub path: PathBuf,
    /// gtk-4.0 settings.ini present inside the theme.
    pub has_gtk4_settings: bool,
}

/// Scan a themes root (e.g. ~/.themes or /usr/share/themes) for GTK4 themes.
pub fn scan_themes(root: &Path) -> Vec<ThemeEntry> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root) else {
        return out;
    };
    for ent in rd.flatten() {
        let dir = ent.path();
        if !dir.is_dir() {
            continue;
        }
        let gtk4 = dir.join("gtk-4.0");
        let has_settings = gtk4.join("settings.ini").is_file() || gtk4.is_dir();
        if has_settings {
            out.push(ThemeEntry {
                name: ent.file_name().to_string_lossy().to_string(),
                path: dir,
                has_gtk4_settings: gtk4.join("settings.ini").is_file(),
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// GTK4-related filesystem locations under a config home.
pub fn gtk4_config_dir(config_home: &Path) -> PathBuf {
    config_home.join("gtk-4.0")
}

/// Load settings from `<config_home>/gtk-4.0/settings.ini`.
pub fn load_settings(config_home: &Path) -> Result<GtkSettings, GtkError> {
    let p = gtk4_config_dir(config_home).join("settings.ini");
    match std::fs::read_to_string(&p) {
        Ok(t) => GtkSettings::parse(&t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(GtkSettings::default()),
        Err(e) => Err(GtkError::Io(e.kind())),
    }
}

/// Save settings atomically (temp + rename) under gtk-4.0/.
pub fn save_settings(config_home: &Path, s: &GtkSettings) -> Result<(), GtkError> {
    let dir = gtk4_config_dir(config_home);
    std::fs::create_dir_all(&dir).map_err(|e| GtkError::Io(e.kind()))?;
    let path = dir.join("settings.ini");
    let tmp = dir.join("settings.ini.tmp");
    std::fs::write(&tmp, s.encode()).map_err(|e| GtkError::Io(e.kind()))?;
    std::fs::rename(&tmp, &path).map_err(|e| GtkError::Io(e.kind()))
}

/// Current dark preference: "prefer-dark" | "prefer-light" | "default".
pub fn dark_preference(s: &GtkSettings) -> &'static str {
    match s.get("gtk-application-prefer-dark-theme") {
        Some("true") => "prefer-dark",
        Some("false") => "prefer-light",
        _ => "default",
    }
}

/// GTK4 errors.
#[derive(Debug)]
pub enum GtkError {
    Malformed(String),
    Io(std::io::ErrorKind),
}

impl fmt::Display for GtkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(m) => write!(f, "malformed settings.ini: {m}"),
            Self::Io(k) => write!(f, "io error: {k:?}"),
        }
    }
}

impl std::error::Error for GtkError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrange_act_assert_settings_roundtrip() {
        // Arrange
        let mut s = GtkSettings::default();
        s.set("gtk-theme-name", "Adwaita-dark");
        s.set("gtk-application-prefer-dark-theme", "true");
        // Act
        let back = GtkSettings::parse(&s.encode()).unwrap();
        // Assert
        assert_eq!(back.get("gtk-theme-name"), Some("Adwaita-dark"));
        assert_eq!(dark_preference(&back), "prefer-dark");
    }

    #[test]
    fn settings_set_replaces_and_preserves_order() {
        // Arrange
        let mut s = GtkSettings::default();
        s.set("a", "1");
        s.set("b", "2");
        // Act
        s.set("a", "9");
        // Assert
        assert_eq!(
            s.settings,
            vec![("a".into(), "9".into()), ("b".into(), "2".into())]
        );
    }

    #[test]
    fn load_save_atomic_roundtrip() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("sigmaos-gtk4-{}", std::process::id()));
        let mut s = GtkSettings::default();
        s.set("gtk-theme-name", "TestTheme");
        // Act
        save_settings(&dir, &s).unwrap();
        let loaded = load_settings(&dir).unwrap();
        // Assert
        assert_eq!(loaded.get("gtk-theme-name"), Some("TestTheme"));
        assert!(!gtk4_config_dir(&dir).join("settings.ini.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_themes_finds_gtk4_dirs() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("sigmaos-themes-{}", std::process::id()));
        let t = dir.join("MyTheme").join("gtk-4.0");
        std::fs::create_dir_all(&t).unwrap();
        std::fs::write(t.join("settings.ini"), "[Settings]\n").unwrap();
        // Act
        let themes = scan_themes(&dir);
        // Assert
        assert_eq!(themes.len(), 1);
        assert_eq!(themes[0].name, "MyTheme");
        assert!(themes[0].has_gtk4_settings);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn malformed_settings_rejected() {
        // Arrange / Act / Assert
        assert!(GtkSettings::parse("[Settings]\nno-equals-here\n").is_err());
        assert!(GtkSettings::parse("[Other]\nx=y\n").is_ok()); // non-Settings group ignored
    }
}
