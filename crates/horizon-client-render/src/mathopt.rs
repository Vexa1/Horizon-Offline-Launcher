//! Phase 4b's exact-arithmetic items: switches and their runtime check.
//!
//! `HORIZON_NO_MATH_<n>=1` turns item `n` off, so a run with and a run
//! without it can be compared on one machine (`3` is the mesher's set-bit
//! rows, `9` the translucent insertion sort, `12` whole buried sections).
//! With `HORIZON_VERIFY_MATH=1` the item's reference runs beside it and any
//! difference is logged as `MISMATCH <item> <details>`; each item's check
//! covers its first [`VERIFY_SECTIONS`] runs (a busy mesher cannot use up the
//! sorts' budget), so a normal run stays usable while the log still shows
//! mismatches on real data. Off (the default) every question is one relaxed
//! load of a `OnceLock`'d bit mask.
//!
//! The flags are read once, on the first question: a set at startup (the
//! launcher passes them through) is the only supported use.
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering},
};

/// Set-bit rows in the section mesher (`mesher::non_air_rows`).
pub const ROWS: u8 = 3;
/// Insertion sort of a section's translucent quads (`gfx::translucency`).
pub const SORT: u8 = 9;
/// Whole sections with nothing to draw (`Mesher::uniform_buried`).
pub const BURIED: u8 = 12;

/// The items this build has. Listing them turns each one's switch on the
/// command line into an assertion that it exists.
const ITEMS: [u8; 3] = [ROWS, SORT, BURIED];

/// How many meshes and sorts the runtime check looks at before it stops and
/// says so (each checked one costs its reference run too).
pub const VERIFY_SECTIONS: u64 = 2000;

/// The item's name for logs.
pub fn name(item: u8) -> &'static str {
    match item {
        ROWS => "3 mesher-set-bit-rows",
        SORT => "9 translucent-insertion-sort",
        BURIED => "12 uniform-buried-sections",
        _ => "unknown",
    }
}

/// What the environment asked for: a bit per disabled item, and whether to
/// run the reference beside each item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    off: u32,
    verify: bool,
}

/// `HORIZON_*` truthiness: `1`, `on`, `yes` or `true` (any case, trimmed).
fn truthy(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "on" | "yes" | "true"
        )
    })
}

impl Ask {
    /// The ask `env` describes, without touching the process environment.
    fn from_values(mut env: impl FnMut(&str) -> Option<String>) -> Self {
        let mut off = 0;
        for item in ITEMS {
            if truthy(env(&format!("HORIZON_NO_MATH_{item}")).as_deref()) {
                off |= 1 << item;
            }
        }
        Self {
            off,
            verify: truthy(env("HORIZON_VERIFY_MATH").as_deref()),
        }
    }

    /// The ask the process environment describes.
    fn from_env() -> Self {
        Self::from_values(|key| std::env::var(key).ok())
    }

    fn enabled(&self, item: u8) -> bool {
        self.off & (1 << item) == 0
    }
}

static ASK: OnceLock<Ask> = OnceLock::new();

fn ask() -> &'static Ask {
    ASK.get_or_init(Ask::from_env)
}

/// Whether `item` runs (on unless `HORIZON_NO_MATH_<item>` is set).
pub fn enabled(item: u8) -> bool {
    ask().enabled(item)
}

/// Whether the reference should run beside the items.
pub fn verify() -> bool {
    ask().verify
}

/// The checks each item has taken, and how many of its runs differed. Each
/// item has its own budget: a busy mesher must not use up the sorts'.
static CHECKED: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];
static MISMATCHES: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];

/// Take one slot of `item`'s runtime check: true while its first
/// [`VERIFY_SECTIONS`] runs may also run the reference.
pub fn verify_section(item: u8) -> bool {
    verify()
        && CHECKED[usize::from(item) % CHECKED.len()].fetch_add(1, Ordering::Relaxed)
            < VERIFY_SECTIONS
}

/// Log a difference the runtime check found. The first eight of each item and
/// then every thousandth are logged, so a mismatch early in the world cannot
/// hide the rest of the log.
pub fn mismatch(item: u8, details: std::fmt::Arguments<'_>) {
    let slot = usize::from(item) % MISMATCHES.len();
    let count = MISMATCHES[slot].fetch_add(1, Ordering::Relaxed) + 1;
    if count <= 8 || count.is_multiple_of(1000) {
        log::warn!("MISMATCH {}: {details} ({count} so far)", name(item));
    }
}

/// The runtime check's failures so far, for tests and `HORIZON_PROFILE`'s line.
pub fn mismatches(item: u8) -> u64 {
    MISMATCHES[usize::from(item) % MISMATCHES.len()].load(Ordering::Relaxed)
}

/// A `MISMATCH` line's details, without allocating when the check is off.
#[macro_export]
macro_rules! math_mismatch {
    ($item:expr, $($arg:tt)*) => {
        $crate::mathopt::mismatch($item, format_args!($($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(vars: &[(&str, &str)]) -> Ask {
        Ask::from_values(|key| {
            vars.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_owned())
        })
    }

    #[test]
    fn every_item_runs_by_default() {
        let ask = ask(&[]);
        for item in ITEMS {
            assert!(ask.enabled(item), "item {item}");
        }
        assert!(!ask.verify);
    }

    #[test]
    fn one_switch_turns_off_only_its_item() {
        for item in ITEMS {
            let key = format!("HORIZON_NO_MATH_{item}");
            let ask = ask(&[(&key, "1")]);
            for other in ITEMS {
                assert_eq!(ask.enabled(other), other != item, "item {other}");
            }
            assert!(!ask.verify);
        }
    }

    #[test]
    fn truthiness_matches_the_other_horizon_switches() {
        for value in ["1", "on", "YES", " true ", "True"] {
            assert!(truthy(Some(value)), "{value}");
        }
        for value in ["0", "off", "no", "false", "", "2"] {
            assert!(!truthy(Some(value)), "{value}");
        }
        assert!(!truthy(None));
        assert!(ask(&[("HORIZON_VERIFY_MATH", "on")]).verify);
    }

    #[test]
    fn unknown_switches_change_nothing() {
        let ask = ask(&[
            ("HORIZON_NO_MATH_4", "1"),
            ("HORIZON_NO_MATH_99", "1"),
            ("HORIZON_VERIFY_MATH", "0"),
        ]);
        for item in ITEMS {
            assert!(ask.enabled(item));
        }
        assert!(!ask.verify);
    }

    #[test]
    fn names_say_what_the_item_is() {
        for item in ITEMS {
            let name = name(item);
            assert!(name.starts_with(&item.to_string()), "{name}");
            assert!(name.len() > 2, "{name}");
        }
    }
}
