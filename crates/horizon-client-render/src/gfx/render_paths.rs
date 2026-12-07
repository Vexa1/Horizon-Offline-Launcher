//! Which render paths a device runs.
//!
//! Intel's Gen7 Metal driver (Ivy Bridge: the HD 4000 of a mid-2012 MacBook
//! Pro) refuses every compute pipeline and only partly implements the indirect
//! draws multi-draw writes. Frames there take the paths that cannot go wrong:
//! one call per section, no occlusion culling, no multi-draw. `safe` picks
//! them, `HORIZON_SAFE_RENDER` overrides the choice (`1` on, `0` off) for A/B
//! checks, and `Renderer::new` logs which paths a start ran so a log says it.
//!
//! The choice changes no pixel: the same draws reach the GPU, one at a time
//! instead of through the compute pass and the indirect buffer that make them
//! one. It only costs frame time, which a driver that would draw them wrongly
//! (or spend seconds compiling what it then refuses) repays.

/// What a frame may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paths {
    /// One indirect draw for many sections (`INDIRECT_FIRST_INSTANCE`).
    pub multi_draw: bool,
    /// Occlusion culling's two-phase test (`cull`).
    pub occlusion: bool,
    /// Flat section draws, the compute pass that turns sections into one
    /// index list (`flat`).
    pub flat: bool,
}

/// The safe paths: what a device whose compute shaders and indirect draws
/// cannot be trusted draws with.
pub const SAFE: Paths = Paths {
    multi_draw: false,
    occlusion: false,
    flat: false,
};

/// `HORIZON_SAFE_RENDER`'s value: `1`/`on`/`yes`/`true` asks for the safe
/// paths, `0`/`off`/`no`/`false` for the device's own. Anything else (unset
/// included) leaves the choice to [`safe`].
fn requested(value: Option<&str>) -> Option<bool> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "yes" | "true" => Some(true),
        "0" | "off" | "no" | "false" => Some(false),
        _ => None,
    }
}

/// Why the safe paths run, for the log, or `None` when the device runs its own.
pub fn safe(info: &wgpu::AdapterInfo, env: Option<&str>) -> Option<&'static str> {
    if let Some(on) = requested(env) {
        return on.then_some("HORIZON_SAFE_RENDER");
    }
    if super::compute::refuses_compute(info) {
        return Some("this GPU refuses compute pipelines");
    }
    // A start whose flatten pipeline the driver refused left the same sections
    // to draw one call each: the next start must not turn multi-draw and
    // occlusion culling back on around a compute pass that cannot run.
    if super::compute::refused_before("Flatten section draws") {
        return Some("a compute pipeline was refused on an earlier start");
    }
    None
}

/// The paths for `info`: [`SAFE`] where [`safe`] says so, else `supported`,
/// what the device reported it can do.
pub fn choose(info: &wgpu::AdapterInfo, env: Option<&str>, supported: Paths) -> Paths {
    match safe(info, env) {
        Some(_) => SAFE,
        None => supported,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intel(name: &str) -> wgpu::AdapterInfo {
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

    const ALL: Paths = Paths {
        multi_draw: true,
        occlusion: true,
        flat: true,
    };

    /// The HD 4000 gets the safe paths by itself; a newer GPU keeps every one
    /// it reported.
    #[test]
    fn the_gen7_metal_gpu_draws_safely_and_others_as_reported() {
        let hd4000 = intel("Intel HD Graphics 4000");
        assert_eq!(safe(&hd4000, None), Some("this GPU refuses compute pipelines"));
        assert_eq!(choose(&hd4000, None, ALL), SAFE);
        let m1 = wgpu::AdapterInfo {
            name: "Apple M1".into(),
            ..intel("Intel HD Graphics 4000")
        };
        assert_eq!(safe(&m1, None), None);
        assert_eq!(choose(&m1, None, ALL), ALL);
    }

    /// The environment overrides the GPU either way, and unknown values leave
    /// it alone.
    #[test]
    fn safe_render_overrides_the_choice() {
        let hd4000 = intel("Intel HD Graphics 4000");
        assert_eq!(choose(&hd4000, Some("0"), ALL), ALL);
        assert_eq!(choose(&hd4000, Some("off"), ALL), ALL);
        let m1 = wgpu::AdapterInfo {
            name: "Apple M1".into(),
            ..intel("Intel HD Graphics 4000")
        };
        assert_eq!(choose(&m1, Some("1"), ALL), SAFE);
        assert_eq!(choose(&m1, Some("on"), ALL), SAFE);
        assert_eq!(choose(&m1, Some("maybe"), ALL), ALL);
        assert_eq!(safe(&m1, Some("1")), Some("HORIZON_SAFE_RENDER"));
    }
}
