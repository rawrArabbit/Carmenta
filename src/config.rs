use clap::{CommandFactory, FromArgMatches, Parser};
use clap::parser::ValueSource;
use crate::preferences::Preferences;

const MIN_WINDOW_WIDTH: i64 = 280;
const MAX_WINDOW_WIDTH: i64 = 1400;
const MIN_WINDOW_HEIGHT: i64 = 320;
const MAX_WINDOW_HEIGHT: i64 = 1400;
const MIN_SCALE: f64 = 0.5;
const MAX_SCALE: f64 = 4.0;

fn parse_scale(s: &str) -> Result<f64, String> {
    let value: f64 = s
        .parse()
        .map_err(|_| format!("`{s}` is not a valid number"))?;
    if !value.is_finite() || !(MIN_SCALE..=MAX_SCALE).contains(&value) {
        return Err(format!("scale must be between {MIN_SCALE} and {MAX_SCALE}"));
    }
    Ok(value)
}

#[derive(Debug, Clone, Parser, PartialEq)]
#[command(name = "carmenta", about = "Fast emoji picker for Linux", version)]
pub struct AppConfig {
    #[arg(
        long,
        default_value_t = 420,
        value_parser = clap::value_parser!(i32).range(MIN_WINDOW_WIDTH..=MAX_WINDOW_WIDTH),
        help = "Window width in pixels"
    )]
    pub width: i32,

    #[arg(
        long,
        default_value_t = 480,
        value_parser = clap::value_parser!(i32).range(MIN_WINDOW_HEIGHT..=MAX_WINDOW_HEIGHT),
        help = "Window height in pixels"
    )]
    pub height: i32,

    #[arg(
        long = "disable-gifs",
        default_value_t = false,
        help = "Hide GIF tab to reduce resource usage"
    )]
    pub disable_gifs: bool,

    #[arg(
        long = "close-on-select",
        default_value_t = false,
        help = "Close the window automatically after selecting an item"
    )]
    pub close_on_select: bool,

    #[arg(
        long = "prewarm",
        default_value_t = false,
        help = "Start resident in the background without showing the window (warms caches so the first invocation is instant)"
    )]
    pub prewarm: bool,

    #[arg(
        long = "vim",
        default_value_t = false,
        help = "Enable Vim-style navigation: hjkl inside the focused zone, Alt+hjkl between zones"
    )]
    pub vim: bool,

    #[arg(
        long,
        default_value_t = 1.0,
        value_parser = parse_scale,
        help = "UI scale multiplier for emoji/kaomoji/symbols/GIFs (e.g. 1.25 = 125%)"
    )]
    pub scale: f64,
}

impl AppConfig {
    pub fn try_parse_with_preferences<I, T>(args: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        Self::parse_with(args, &crate::preferences::get())
    }

    fn parse_with<I, T>(args: I, prefs: &Preferences) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        let matches = Self::command().try_get_matches_from(args)?;
        let mut config = Self::from_arg_matches(&matches)?;
        let explicit = |name| matches.value_source(name) == Some(ValueSource::CommandLine);
        if !explicit("scale") {
            config.scale = prefs.scale;
        }
        if !explicit("close_on_select") {
            config.close_on_select = prefs.close_on_select;
        }
        if prefs.remember_size {
            if !explicit("width") {
                config.width = prefs.width;
            }
            if !explicit("height") {
                config.height = prefs.height;
            }
        }
        Ok(config)
    }

    pub fn gifs_enabled(&self) -> bool {
        !self.disable_gifs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preferences_apply_to_plain_launch_but_cli_wins() {
        let mut p = Preferences::default();
        p.scale = 1.49;
        p.width = 750;
        p.height = 550;
        p.close_on_select = false;
        let normal = AppConfig::parse_with(["carmenta"], &p).unwrap();
        assert_eq!((normal.scale, normal.width, normal.height), (1.49, 750, 550));
        assert!(!normal.close_on_select);
        let cli = AppConfig::parse_with(["carmenta", "--scale", "1", "--width", "420",
            "--close-on-select", "--prewarm", "--vim", "--disable-gifs"], &p).unwrap();
        assert_eq!((cli.scale, cli.width, cli.height), (1.0, 420, 550));
        assert!(cli.close_on_select && cli.prewarm && cli.vim && cli.disable_gifs);
        p.remember_size = false;
        let normal = AppConfig::parse_with(["carmenta"], &p).unwrap();
        assert_eq!((normal.width, normal.height), (420, 480));
        assert!(AppConfig::parse_with(["carmenta", "--scale", "NaN"], &p).is_err());
    }
}
