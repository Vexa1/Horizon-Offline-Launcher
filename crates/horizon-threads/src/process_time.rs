//! The process's own CPU time, for the profiler: reading it must not cost a
//! process spawn, since the report runs on the render thread.

/// The CPU time this process has used, user and system, in seconds.
#[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
pub fn cpu_seconds() -> Option<f64> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    // SAFETY: getrusage fills the struct it is given for RUSAGE_SELF, and the
    // struct is only read when it says it did.
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: getrusage returned 0, so it initialised the struct.
    let usage = unsafe { usage.assume_init() };
    let seconds = |tv: libc::timeval| tv.tv_sec as f64 + tv.tv_usec as f64 / 1e6;
    Some(seconds(usage.ru_utime) + seconds(usage.ru_stime))
}

/// The CPU time this process has used, user and system, in seconds.
#[cfg(windows)]
pub fn cpu_seconds() -> Option<f64> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let empty = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut creation, mut exit, mut kernel, mut user) = (empty, empty, empty, empty);
    // SAFETY: four writable FILETIMEs and the current process's pseudo-handle,
    // which needs no closing.
    let read = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    } != 0;
    if !read {
        return None;
    }
    // 100 ns units, user and kernel.
    let ticks =
        |t: FILETIME| f64::from(t.dwLowDateTime) + f64::from(t.dwHighDateTime) * 4_294_967_296.0;
    Some((ticks(kernel) + ticks(user)) / 1e7)
}

#[cfg(test)]
mod tests {
    use super::cpu_seconds;

    /// The figure the profile quotes is this process's own CPU time: it can
    /// only grow, and it can never be negative.
    #[test]
    fn cpu_time_only_grows() {
        let (Some(a), Some(b)) = (cpu_seconds(), cpu_seconds()) else {
            return;
        };
        assert!(a >= 0.0);
        assert!(b >= a);
    }
}

/// The CPU time this process has used, user and system, in seconds.
#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_vendor = "apple",
    windows
)))]
pub fn cpu_seconds() -> Option<f64> {
    None
}
