//! [`super::LOW_SETTINGS`]: the game's own option keys, set to the values this Mac plays at,
//! and the rest of `options.txt` left alone.
use super::{LOW_SETTINGS, apply_low_settings, apply_low_settings_for, with_settings};
use std::fs;

/// Every key set has a line of its own; the file's other settings keep their place and value,
/// and the keys it already has are replaced rather than added again.
#[test]
fn low_settings_replace_their_keys_and_keep_the_rest() {
    let before = "fov:70\nrenderDistance:32\nlang:en_us\nao:true\nmaxFps:260\n";
    let after = with_settings(before, &LOW_SETTINGS);
    let lines: Vec<&str> = after.lines().collect();
    assert_eq!(
        lines,
        [
            "fov:70",
            "renderDistance:2",
            "lang:en_us",
            "ao:false",
            "maxFps:60",
            "simulationDistance:5",
            "graphicsPreset:fast",
            "renderClouds:false",
            "particles:2",
            "biomeBlendRadius:0",
            "mipmapLevels:0",
            "entityDistanceScaling:0.5",
            "entityShadows:false",
            "enableVsync:true",
        ]
    );
    // Setting them again changes nothing: the file does not grow.
    assert_eq!(with_settings(&after, &LOW_SETTINGS), after);
}

/// An empty or missing file becomes a file of just these settings.
#[test]
fn an_empty_file_becomes_the_safe_settings() {
    let after = with_settings("", &LOW_SETTINGS);
    assert_eq!(after.lines().count(), LOW_SETTINGS.len());
    assert!(after.starts_with("renderDistance:2\n"));
    assert!(after.ends_with('\n'));
}

/// The keys and values are the game's own: the vanilla names it reads at start, at the lowest
/// value each takes (`crates/horizon-client-render/src/options_file.rs`).
#[test]
fn the_settings_are_the_games_own_names_and_minimums() {
    let value = |key: &str| {
        LOW_SETTINGS
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
    };
    assert_eq!(value("renderDistance"), Some("2"));
    assert_eq!(value("simulationDistance"), Some("5"));
    assert_eq!(value("graphicsPreset"), Some("fast"));
    assert_eq!(value("renderClouds"), Some("false"));
    assert_eq!(value("particles"), Some("2"));
    assert_eq!(value("ao"), Some("false"));
    assert_eq!(value("biomeBlendRadius"), Some("0"));
    assert_eq!(value("mipmapLevels"), Some("0"));
    assert_eq!(value("entityDistanceScaling"), Some("0.5"));
    assert_eq!(value("entityShadows"), Some("false"));
    assert_eq!(value("enableVsync"), Some("true"));
    assert_eq!(value("maxFps"), Some("60"));
    // No key twice.
    for (i, (key, _)) in LOW_SETTINGS.iter().enumerate() {
        assert!(
            !LOW_SETTINGS[..i].iter().any(|(earlier, _)| earlier == key),
            "{key} twice"
        );
    }
}

/// The settings land in the home the finished command runs in: an instance or a pack
/// redirects `HORIZON_HOME`, and that is where the game reads `options.txt`.
#[test]
fn the_settings_follow_the_commands_home() {
    let home = std::env::temp_dir().join(format!(
        "horizon-low-settings-command-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let elsewhere = home.with_extension("elsewhere");
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&elsewhere).unwrap();
    let mut cmd = std::process::Command::new("unused");
    cmd.env("HORIZON_HOME", &home).current_dir(&elsewhere);
    let path = apply_low_settings_for(&cmd).unwrap();
    assert_eq!(path, home.join("options.txt"));
    assert!(fs::read_to_string(&path).unwrap().contains("renderDistance:2\n"));
    // Without the variable, the working directory is the game's home.
    let mut cmd = std::process::Command::new("unused");
    cmd.current_dir(&elsewhere);
    let path = apply_low_settings_for(&cmd).unwrap();
    assert_eq!(path, elsewhere.join("options.txt"));
    assert!(fs::read_to_string(&path).unwrap().contains("graphicsPreset:fast\n"));
    fs::remove_dir_all(&home).unwrap();
    fs::remove_dir_all(&elsewhere).unwrap();
}

/// The launcher writes `options.txt` in the game home it runs the game in.
#[test]
fn the_settings_are_written_into_the_game_home() {
    let home = std::env::temp_dir().join(format!(
        "horizon-low-settings-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("options.txt"), "fov:80\n").unwrap();
    let path = apply_low_settings(&home).unwrap();
    assert_eq!(path, home.join("options.txt"));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("fov:80\n"), "{text}");
    assert!(text.contains("renderDistance:2\n"), "{text}");
    assert!(text.contains("graphicsPreset:fast\n"), "{text}");
    fs::remove_dir_all(&home).unwrap();
}
