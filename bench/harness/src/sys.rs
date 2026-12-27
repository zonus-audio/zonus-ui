//! The three OS measurements the recorder needs: the calling thread's CPU time, the process's CPU
//! time, and the process's peak resident memory.

use std::time::Duration;

/// CPU time consumed by the calling thread. Read it on the UI thread: the wall clock between two
/// points partly measures the scheduler, this measures the work.
pub fn thread_cpu_time() -> Duration {
    imp::thread_cpu_time()
}

/// User + system CPU time of the whole process, all threads.
pub fn process_cpu_time() -> Duration {
    imp::process_cpu_time()
}

/// Peak resident set size of the process, in bytes.
pub fn peak_rss_bytes() -> u64 {
    imp::peak_rss_bytes()
}

#[cfg(unix)]
mod imp {
    use std::time::Duration;

    pub fn thread_cpu_time() -> Duration {
        let mut ts = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `ts` is a valid out-pointer; CLOCK_THREAD_CPUTIME_ID exists on Linux and on
        // macOS 10.12+.
        let rc = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
        assert_eq!(rc, 0, "clock_gettime(CLOCK_THREAD_CPUTIME_ID) failed");
        Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32)
    }

    fn rusage() -> libc::rusage {
        // SAFETY: zeroed rusage is a valid value; getrusage fills it.
        let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
        let rc = unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut ru) };
        assert_eq!(rc, 0, "getrusage failed");
        ru
    }

    fn timeval(tv: libc::timeval) -> Duration {
        Duration::new(tv.tv_sec as u64, (tv.tv_usec as u32) * 1000)
    }

    pub fn process_cpu_time() -> Duration {
        let ru = rusage();
        timeval(ru.ru_utime) + timeval(ru.ru_stime)
    }

    pub fn peak_rss_bytes() -> u64 {
        let max = rusage().ru_maxrss as u64;
        // Bytes on macOS, kilobytes on Linux and the BSDs.
        if cfg!(target_os = "macos") {
            max
        } else {
            max * 1024
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentThread, GetProcessTimes, GetThreadTimes,
    };

    fn filetime(ft: FILETIME) -> Duration {
        // 100 ns units.
        let ticks = ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
        Duration::from_nanos(ticks * 100)
    }

    const ZERO: FILETIME = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };

    pub fn thread_cpu_time() -> Duration {
        let (mut c, mut e, mut k, mut u) = (ZERO, ZERO, ZERO, ZERO);
        // SAFETY: pseudo-handle of the current thread, valid out-pointers.
        let ok = unsafe { GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u) };
        assert!(ok != 0, "GetThreadTimes failed");
        filetime(k) + filetime(u)
    }

    pub fn process_cpu_time() -> Duration {
        let (mut c, mut e, mut k, mut u) = (ZERO, ZERO, ZERO, ZERO);
        // SAFETY: pseudo-handle of the current process, valid out-pointers.
        let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
        assert!(ok != 0, "GetProcessTimes failed");
        filetime(k) + filetime(u)
    }

    pub fn peak_rss_bytes() -> u64 {
        // SAFETY: zeroed counters with cb set; pseudo-handle of the current process.
        let mut pmc: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
        pmc.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) };
        assert!(ok != 0, "GetProcessMemoryInfo failed");
        pmc.PeakWorkingSetSize as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thread_clock_counts_work_not_sleep() {
        let t0 = thread_cpu_time();
        std::thread::sleep(Duration::from_millis(100));
        let slept = thread_cpu_time() - t0;

        // Spin until the thread's clock has counted 60 ms of work. Not for a fixed 100 ms of wall
        // time: on a loaded machine (the Docker smoke test) the thread is preempted, and 100 ms of
        // wall time was 53 ms of its CPU.
        let t1 = thread_cpu_time();
        let mut x = 0u64;
        let give_up = std::time::Instant::now() + Duration::from_secs(5);
        while thread_cpu_time() - t1 < Duration::from_millis(60)
            && std::time::Instant::now() < give_up
        {
            for _ in 0..10_000 {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
            }
        }
        std::hint::black_box(x);
        let worked = thread_cpu_time() - t1;

        assert!(
            slept < Duration::from_millis(20),
            "100 ms of sleep cost {slept:?} of thread CPU"
        );
        assert!(
            worked >= Duration::from_millis(60),
            "5 s of spinning counted only {worked:?} of thread CPU"
        );
    }

    #[test]
    fn peak_rss_is_plausible() {
        let rss = peak_rss_bytes();
        assert!(rss > 1 << 20 && rss < 1 << 36, "peak RSS {rss} bytes");
    }
}
