//! Loading the COSMIC theme.

use cosmic_config::CosmicConfigEntry;
use cosmic_theme::Theme;
use tracing::warn;

/// The theme as configured, or the whole default theme if any part of it can't
/// be read. Mixing the readable keys with defaults gives clashing colors.
pub fn or_default<E: std::fmt::Debug>(
    loaded: Result<Theme, (Vec<E>, Theme)>,
    default: fn() -> Theme,
) -> Theme {
    loaded.unwrap_or_else(|(errors, _partial)| {
        for error in errors {
            warn!("Error loading theme, using the default one: {error:?}");
        }
        default()
    })
}

pub fn load(
    config: Result<cosmic_config::Config, cosmic_config::Error>,
    default: fn() -> Theme,
) -> Theme {
    match config {
        Ok(config) => or_default(Theme::get_entry(&config), default),
        Err(error) => {
            warn!("Error opening the theme config, using the default theme: {error}");
            default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_theme_is_replaced_as_a_whole() {
        let mut partial = Theme::dark_default();
        partial.name = "half read".into();
        let loaded = or_default(Err((vec!["bad key"], partial)), Theme::light_default);
        assert_eq!(loaded, Theme::light_default());
    }

    #[test]
    fn a_good_theme_is_kept() {
        let loaded = or_default::<()>(Ok(Theme::dark_default()), Theme::light_default);
        assert_eq!(loaded, Theme::dark_default());
    }
}
