//! Compute pipelines a device refuses.
//!
//! Metal 1.0 (Intel HD 4000 and the rest of Ivy Bridge) answers every compute
//! pipeline with "Compiler encountered an internal error" (domain
//! `CompilerError`, code 1). The driver runs its compiler before it fails, so
//! one refusal costs seconds; a start builds the renderer up to three times,
//! and each build used to ask again. A refusal is remembered here — for the
//! rest of the run, and in a small file keyed by the GPU, the macOS version and
//! this build — so no later build or start pays for it again.
//!
//! Nothing here changes what is drawn. Every optional compute pipeline that is
//! skipped has a CPU path that draws the same picture (`animate`, `entity_skin`,
//! `flat`); the others only exist for a shader pack or a setting that is off.
//!
//! `HORIZON_NO_COMPUTE=1` skips them all (A/B checks of the CPU paths).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// The GPUs whose Metal 1.0 driver refuses every compute pipeline Horizon
/// makes: Intel's Gen7 graphics (Ivy Bridge; the mid-2012 MacBook Pro's HD
/// Graphics 4000 among them). Their render pipelines compile, so the CPU
/// paths apply and the picture is unchanged.
const REFUSES_COMPUTE: [&str; 3] = ["HD Graphics 4000", "HD Graphics 2500", "HD Graphics P4000"];

/// Whether `info` is one of those GPUs.
pub fn refuses_compute(info: &wgpu::AdapterInfo) -> bool {
    info.backend == wgpu::Backend::Metal
        && REFUSES_COMPUTE
            .iter()
            .any(|name| info.name.contains(name))
}

/// The adapter this run renders with, set once by `Renderer::new`: the refusal
/// cache and the GPU check are about it.
static ADAPTER: OnceLock<wgpu::AdapterInfo> = OnceLock::new();

/// Makes `info` the adapter that [`skip`] and [`refused_by`] talk about.
pub fn set_adapter(info: &wgpu::AdapterInfo) {
    let _ = ADAPTER.set(info.clone());
}

/// `HORIZON_NO_COMPUTE`: every optional compute pipeline skipped, so the CPU
/// paths draw (A/B checks, and a driver known to fail on them).
pub fn no_compute() -> bool {
    std::env::var_os("HORIZON_NO_COMPUTE").is_some()
}

/// Whether `label`'s pipeline must not be created: the device refused it
/// before, the GPU refuses all of them, or `HORIZON_NO_COMPUTE` asks for the
/// CPU paths. A skipped pipeline costs no compilation at all.
pub fn skip(label: &str) -> bool {
    if no_compute() {
        return true;
    }
    let Some(info) = ADAPTER.get() else {
        return false;
    };
    refuses_compute(info) || refused(info, label)
}

/// [`skip`], logging once per run which path draws instead (`fallback` names
/// it). The log then says which paths a frame ran, on the first start.
pub fn skip_logged(label: &'static str, fallback: &str) -> bool {
    if !skip(label) {
        return false;
    }
    if note_skipped(label) {
        log::info!("Horizon renderer: {label} skipped; {fallback}");
    }
    true
}

/// The labels skipped this run, in the order they were first skipped, for the
/// render paths line.
pub fn skipped() -> Vec<&'static str> {
    skipped_list()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// The one list behind [`skipped`] and [`note_skipped`]: two statics would leave
/// [`skipped`] always empty, and the paths line with no paths to name.
fn skipped_list() -> &'static Mutex<Vec<&'static str>> {
    static SKIPPED: OnceLock<Mutex<Vec<&'static str>>> = OnceLock::new();
    SKIPPED.get_or_init(Default::default)
}

/// Remembers a label as skipped for [`skipped`], returning whether it is new.
fn note_skipped(label: &'static str) -> bool {
    let mut skipped = skipped_list()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if skipped.contains(&label) {
        return false;
    }
    skipped.push(label);
    true
}

/// The file refusals are kept in: `cache/compute-pipelines.txt` of the game
/// home (`~/Library/Application Support/horizon/cache` by default).
fn path() -> PathBuf {
    crate::logging::game_home()
        .join("cache")
        .join("compute-pipelines.txt")
}

/// One GPU, OS and build's refused labels.
#[derive(Default)]
struct Cache {
    loaded: bool,
    key: String,
    labels: BTreeSet<String>,
}

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// What a refusal is remembered against: the GPU, its driver, the OS version
/// and this build. A macOS or Horizon update may fix the driver, so it starts
/// with a clean slate.
fn cache_key(info: &wgpu::AdapterInfo) -> String {
    format!(
        "{} | {:?} | {} | {} | {}",
        info.name,
        info.backend,
        info.driver,
        os_version(),
        crate::crash::version()
    )
}

/// The OS version, which Metal's compiler belongs to. Read from the system's
/// `SystemVersion.plist` on macOS; the platform name elsewhere.
fn os_version() -> String {
    #[cfg(target_os = "macos")]
    if let Some(version) = std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist")
        .ok()
        .as_deref()
        .and_then(product_version)
    {
        return version.to_owned();
    }
    std::env::consts::OS.to_owned()
}

/// `ProductVersion`'s string in a `SystemVersion.plist`. Only macOS reads it;
/// the test covers the parsing on every host.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn product_version(plist: &str) -> Option<&str> {
    let after = plist.split_once("<key>ProductVersion</key>")?.1;
    let start = after.split_once("<string>")?.1;
    Some(start.split_once("</string>")?.0.trim())
}

/// A cache file's key and labels.
fn parse(text: &str) -> (String, BTreeSet<String>) {
    let mut key = String::new();
    let mut labels = BTreeSet::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("key=") {
            key = rest.trim().to_owned();
        } else if let Some(label) = line.strip_prefix("refused=") {
            let label = label.trim();
            if !label.is_empty() {
                labels.insert(label.to_owned());
            }
        }
    }
    (key, labels)
}

fn format(key: &str, labels: &BTreeSet<String>) -> String {
    let mut text = format!(
        "# Compute pipelines this GPU's driver refused (Horizon {version}).\n\
         # Keyed by GPU, driver, OS version and build: a newer one starts clean.\n\
         key={key}\n",
        version = crate::crash::version()
    );
    for label in labels {
        text.push_str("refused=");
        text.push_str(label);
        text.push('\n');
    }
    text
}

/// Reads the cache file into `cache` once for this run.
fn load(cache: &mut Cache, info: &wgpu::AdapterInfo) {
    if cache.loaded {
        return;
    }
    cache.loaded = true;
    cache.key = cache_key(info);
    if let Ok(text) = std::fs::read_to_string(path()) {
        let (key, labels) = parse(&text);
        if key == cache.key {
            cache.labels = labels;
        }
    }
}

/// Whether `info` refused `label` before, reading the cache file once.
fn refused(info: &wgpu::AdapterInfo, label: &str) -> bool {
    let mut cache = cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    load(&mut cache, info);
    cache.labels.contains(label)
}

/// Whether this GPU's cache already records `label` as refused, a previous
/// start's compile: [`super::render_paths`] asks before any pipeline is built,
/// so a flatten refusal the name check cannot know also picks the safe paths.
/// False until [`set_adapter`] named the GPU: there is no key to match yet.
pub fn refused_before(label: &str) -> bool {
    let Some(info) = ADAPTER.get() else {
        return false;
    };
    let mut cache = cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    load(&mut cache, info);
    cache.labels.contains(label)
}

/// Remembers that the device refused `label`'s pipeline, with the error `e` it
/// gave: the CPU path draws from now on, in this run and the next ones, without
/// the driver compiling it again.
pub fn refused_by(label: &str, e: &dyn std::fmt::Display) {
    let Some(info) = ADAPTER.get() else {
        log::warn!("Horizon renderer: {label} unavailable ({e})");
        return;
    };
    if refuses_compute(info) || no_compute() {
        // The GPU (or the environment) already says so: no file to keep.
        log::warn!("Horizon renderer: {label} unavailable ({e})");
        return;
    }
    let mut cache = cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    load(&mut cache, info);
    if !cache.labels.insert(label.to_owned()) {
        log::warn!("Horizon renderer: {label} unavailable ({e})");
        return;
    }
    let text = format(&cache.key, &cache.labels);
    let path = path();
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, text));
    match written {
        Ok(()) => log::warn!(
            "Horizon renderer: {label} unavailable ({e}); remembered in {}",
            path.display()
        ),
        Err(write) => log::warn!(
            "Horizon renderer: {label} unavailable ({e}); could not write {}: {write}",
            path.display()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intel_metal(name: &str) -> wgpu::AdapterInfo {
        wgpu::AdapterInfo {
            name: name.to_owned(),
            vendor: 0x8086,
            device: 0x0166,
            device_type: wgpu::DeviceType::IntegratedGpu,
            device_pci_bus_id: String::new(),
            driver: "Metal".into(),
            driver_info: "".into(),
            subgroup_min_size: 0,
            subgroup_max_size: 0,
            transient_saves_memory: None,
            limit_bucket: None,
            backend: wgpu::Backend::Metal,
        }
    }

    /// Ivy Bridge's Metal 1.0 driver is the one that refuses compute pipelines;
    /// newer Intel GPUs and other backends are not touched.
    #[test]
    fn only_gen7_metal_refuses_compute() {
        assert!(refuses_compute(&intel_metal("Intel HD Graphics 4000")));
        assert!(refuses_compute(&intel_metal("Intel(R) HD Graphics 2500")));
        assert!(refuses_compute(&intel_metal("Intel HD Graphics P4000")));
        assert!(!refuses_compute(&intel_metal("Intel HD Graphics 5000")));
        assert!(!refuses_compute(&intel_metal("Intel(R) Iris(TM) Plus Graphics")));
        let mut vulkan = intel_metal("Intel HD Graphics 4000");
        vulkan.backend = wgpu::Backend::Vulkan;
        assert!(!refuses_compute(&vulkan));
        let amd = wgpu::AdapterInfo {
            name: "Apple M1".into(),
            ..intel_metal("Intel HD Graphics 4000")
        };
        assert!(!refuses_compute(&amd));
    }

    /// The file survives a round trip and ignores another GPU's, OS's or
    /// build's answers.
    #[test]
    fn refusals_round_trip_and_belong_to_one_key() {
        let mut labels = BTreeSet::new();
        labels.insert("Flatten section draws".to_owned());
        labels.insert("Entity skinning".to_owned());
        let text = format("Intel HD Graphics 4000 | Metal | Metal 2.0 | 10.15.7 | 26.3", &labels);
        let (key, read) = parse(&text);
        assert_eq!(key, "Intel HD Graphics 4000 | Metal | Metal 2.0 | 10.15.7 | 26.3");
        assert_eq!(read, labels);
        let (other, read) = parse(&text.replace("10.15.7", "10.15.6"));
        assert_ne!(other, key);
        assert_eq!(read, labels);
    }

    /// The paths line names what was skipped: [`skipped`] reads the same list
    /// [`note_skipped`] writes, once per label.
    #[test]
    fn a_skipped_label_is_reported_once() {
        let label = "Flatten section draws (test)";
        assert!(!skipped().contains(&label));
        assert!(note_skipped(label));
        assert!(!note_skipped(label));
        assert!(skipped().contains(&label));
    }

    /// The OS version comes from the plist macOS keeps it in, whatever the
    /// surrounding whitespace.
    #[test]
    fn the_product_version_is_read_from_the_plist() {
        let plist = "<?xml version=\"1.0\"?>\n<plist>\n<dict>\n\
                     \t<key>ProductBuildVersion</key>\n\t<string>19H2</string>\n\
                     \t<key>ProductVersion</key>\n\t<string>10.15.7</string>\n</dict>\n</plist>\n";
        assert_eq!(product_version(plist), Some("10.15.7"));
        assert_eq!(product_version("<plist></plist>"), None);
    }
}
