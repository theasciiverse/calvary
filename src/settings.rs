//! Settings kept between runs: `settings.txt` beside the campaign's
//! progress, one `key = value` a line (the picture mode, the game speed).
//! Also the game speed itself.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

fn path() -> Option<std::path::PathBuf> {
    directories::ProjectDirs::from("", "", "calvary").map(|d| d.data_dir().join("settings.txt"))
}

/// Write a file so that a crash or a full disk on the way leaves the old one
/// whole: to a file beside it first, then renamed over it. Makes the folder.
pub fn write_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    // through a symbolic link, not over it
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.part", std::process::id()));
    let part = path.with_file_name(name);
    let done = std::fs::write(&part, bytes).and_then(|_| std::fs::rename(&part, &path));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

/// The saved value of `key`, if any.
pub fn get(key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path()?).ok()?;
    text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_string())
}

/// Save `key = value`, keeping every other line as it was.
pub fn put(key: &str, value: &str) {
    let Some(path) = path() else { return };
    let old = std::fs::read(&path).unwrap_or_default();
    let mut lines: Vec<String> = String::from_utf8_lossy(&old)
        .lines()
        .filter(|l| l.split_once('=').is_none_or(|(k, _)| k.trim() != key))
        .map(str::to_string)
        .collect();
    lines.push(format!("{key} = {value}"));
    if let Err(e) = write_file(&path, (lines.join("\n") + "\n").as_bytes()) {
        log::warn!("settings not saved: {e}");
    }
}

/// How fast a battle runs. Everything goes faster together (units,
/// economy, the computer, the supertank), as one clock: the 30 Hz tick
/// simply comes round sooner, so the game plays the same, only quicker.
/// The original runs at normal (units 0.08 cells a tick at 10 Hz).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Speed {
    Normal,
    Fast,
    Faster,
}

pub const SPEEDS: [Speed; 3] = [Speed::Normal, Speed::Fast, Speed::Faster];

impl Speed {
    pub fn factor(self) -> f32 {
        match self {
            Speed::Normal => 1.0,
            Speed::Fast => 1.5,
            Speed::Faster => 2.0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Speed::Normal => "normal",
            Speed::Fast => "fast",
            Speed::Faster => "faster",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Speed::Normal => "normal",
            Speed::Fast => "fast (1.5x)",
            Speed::Faster => "faster (2x)",
        }
    }

    pub fn parse(s: &str) -> Option<Speed> {
        SPEEDS.into_iter().find(|p| p.name() == s.trim())
    }

    pub fn next(self) -> Speed {
        SPEEDS[(SPEEDS.iter().position(|&p| p == self).unwrap_or(0) + 1) % SPEEDS.len()]
    }

    pub fn prev(self) -> Speed {
        SPEEDS[(SPEEDS.iter().position(|&p| p == self).unwrap_or(0) + SPEEDS.len() - 1) % SPEEDS.len()]
    }
}

static SPEED: AtomicU8 = AtomicU8::new(0);

pub fn speed() -> Speed {
    SPEEDS[SPEED.load(Ordering::Relaxed) as usize % SPEEDS.len()]
}

pub fn set_speed(s: Speed) {
    SPEED.store(SPEEDS.iter().position(|&p| p == s).unwrap_or(0) as u8, Ordering::Relaxed);
}

/// Choose a speed and remember it.
pub fn choose_speed(s: Speed) {
    set_speed(s);
    log::info!("speed {}", s.name());
    put("speed", s.name());
}

static TURRET_CAMERA: AtomicBool = AtomicBool::new(false);

/// Whether the follow view's camera swings after the turret instead of
/// the hull (L in battle).
pub fn turret_camera() -> bool {
    TURRET_CAMERA.load(Ordering::Relaxed)
}

/// Choose the follow camera and remember it.
pub fn choose_turret_camera(on: bool) {
    TURRET_CAMERA.store(on, Ordering::Relaxed);
    log::info!("follow camera {}", if on { "turret" } else { "hull" });
    put("camera", if on { "turret" } else { "hull" });
}

/// Read the saved speed and follow camera, if any.
pub fn load() {
    if let Some(s) = get("speed").as_deref().and_then(Speed::parse) {
        set_speed(s);
    }
    TURRET_CAMERA.store(get("camera").as_deref() == Some("turret"), Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds_round_trip_and_cycle() {
        for s in SPEEDS {
            assert_eq!(Speed::parse(s.name()), Some(s));
            assert_eq!(s.next().prev(), s);
        }
        assert_eq!(Speed::Faster.next(), Speed::Normal);
    }

    #[test]
    fn a_file_is_replaced_whole_and_its_folder_made() {
        let dir = std::env::temp_dir().join(format!("calvary-write-test-{}", std::process::id()));
        let file = dir.join("deep").join("map.cmap");
        super::write_file(&file, b"one").unwrap();
        super::write_file(&file, b"two").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(dir.join("deep")).unwrap().count(), 1, "nothing left over beside it");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
