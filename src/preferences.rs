//! User preferences, independent of the per-launch command-line overrides.
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, fs, io, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub scale: f64,
    pub background_opacity: i32,
    pub background_blur: bool,
    pub close_on_select: bool,
    pub remember_size: bool,
    pub remember_tab: bool,
    pub width: i32,
    pub height: i32,
    pub tab: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            scale: 1.0,
            background_opacity: 65,
            background_blur: true,
            close_on_select: true,
            remember_size: true,
            remember_tab: true,
            width: 420,
            height: 480,
            tab: "emoji".into(),
        }
    }
}

impl Preferences {
    fn validated(mut self) -> Self {
        if !self.scale.is_finite() || !(0.5..=4.0).contains(&self.scale) {
            self.scale = 1.0;
        }
        self.background_opacity = self.background_opacity.clamp(0, 100);
        self.width = self.width.clamp(280, 1400);
        self.height = self.height.clamp(320, 1400);
        if !matches!(self.tab.as_str(), "emoji" | "kaomoji" | "symbols" | "gifs") {
            self.tab = "emoji".into();
        }
        self
    }

    pub fn browse_tab(&self, gifs_enabled: bool) -> &str {
        if !self.remember_tab || (self.tab == "gifs" && !gifs_enabled) {
            "emoji"
        } else {
            &self.tab
        }
    }

    fn decode(bytes: &[u8]) -> Self {
        serde_json::from_slice::<Self>(bytes).unwrap_or_default().validated()
    }
}

fn path() -> PathBuf {
    gtk4::glib::user_config_dir().join("carmenta").join("preferences.json")
}

fn load() -> Preferences {
    fs::read(path()).map(|bytes| Preferences::decode(&bytes)).unwrap_or_default()
}

fn save(value: &Preferences) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let path = path();
    let parent = path.parent().expect("preferences directory");
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(".preferences.{}.tmp", std::process::id()));
    let result = (|| -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
        let mut file = fs::OpenOptions::new()
            .write(true).create_new(true).mode(0o600).open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&temp, &path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

thread_local! {
    static CURRENT: RefCell<Preferences> = RefCell::new(load());
}

pub fn get() -> Preferences {
    CURRENT.with(|value| value.borrow().clone())
}

pub fn update(change: impl FnOnce(&mut Preferences)) {
    CURRENT.with(|value| {
        let before = value.borrow().clone();
        let mut after = before.clone();
        change(&mut after);
        let after = after.validated();
        if after != before {
            if let Err(error) = save(&after) {
                eprintln!("Could not save Carmenta preferences: {error}");
            }
            *value.borrow_mut() = after;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_partial_preferences() {
        let p = Preferences::decode(br#"{}"#);
        assert_eq!(p, Preferences::default());
        let p = Preferences::decode(br#"{"scale":1.49,"tab":"gifs"}"#);
        assert_eq!(p.scale, 1.49);
        assert_eq!(p.background_opacity, 65);
        assert!(p.background_blur);
        assert_eq!(p.browse_tab(true), "gifs");
        assert_eq!(p.browse_tab(false), "emoji");
    }

    #[test]
    fn invalid_values_and_search_page_never_restore() {
        let p = Preferences::decode(br#"{"scale":99,"width":1,"height":9999,"tab":"results"}"#);
        assert_eq!((p.scale, p.width, p.height), (1.0, 280, 1400));
        assert_eq!(p.browse_tab(true), "emoji");
        assert_eq!(Preferences::decode(b"broken"), Preferences::default());
    }

    #[test]
    fn appearance_opacity_is_bounded() {
        assert_eq!(Preferences::decode(br#"{"background_opacity":150}"#).background_opacity, 100);
        assert_eq!(Preferences::decode(br#"{"background_opacity":-10}"#).background_opacity, 0);
    }

    #[test]
    fn roundtrip_and_disabled_remember_tab() {
        let mut p = Preferences::default();
        p.scale = 1.75;
        p.background_opacity = 40;
        p.background_blur = false;
        p.close_on_select = false;
        p.width = 750;
        p.height = 550;
        p.tab = "gifs".into();
        assert_eq!(Preferences::decode(&serde_json::to_vec(&p).unwrap()), p);
        p.remember_tab = false;
        assert_eq!(p.browse_tab(true), "emoji");
    }
}
