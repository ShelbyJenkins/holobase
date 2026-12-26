//! Holobase Bench - System
//! ========================
//!
//! What only the operating system knows.

use std::{
    env::consts,
    fs::File,
    io::{Seek, Write},
    path::Path,
    time::Instant,
};

pub struct System;

impl System {
    pub fn describe() -> String {
        let cpus = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        let linux = cpus
            .lines()
            .find_map(|line| line.strip_prefix("model name\t: "));
        let windows = std::env::var("PROCESSOR_IDENTIFIER");
        let cpu = linux
            .map(str::to_owned)
            .or(windows.ok())
            .unwrap_or_default();
        let threads = std::thread::available_parallelism().unwrap();

        format!("{} {}, {threads} threads, {cpu}", consts::OS, consts::ARCH)
    }

    /// Returns how many bytes this program has written to files so far.
    #[cfg(windows)]
    pub fn bytes_written() -> u64 {
        use core::ffi::c_void;

        /// Reads, writes and others.
        #[repr(C)]
        #[derive(Default)]
        struct IoCounters {
            operations: [u64; 3],
            bytes: [u64; 3],
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            safe fn GetCurrentProcess() -> *mut c_void;
            fn GetProcessIoCounters(process: *mut c_void, counters: *mut IoCounters) -> i32;
        }

        let mut counters = IoCounters::default();
        // SAFETY: The struct has the layout of Windows' `IO_COUNTERS` and outlives the
        // call, and the handle of the own process is always valid.
        let is_read = unsafe { GetProcessIoCounters(GetCurrentProcess(), &mut counters) };

        assert_ne!(is_read, 0);

        counters.bytes[1]
    }

    /// Returns how many bytes this program has written to files so far.
    #[cfg(target_os = "linux")]
    pub fn bytes_written() -> u64 {
        let io = std::fs::read_to_string("/proc/self/io").unwrap();

        io.lines()
            .find_map(|line| line.strip_prefix("wchar: "))
            .unwrap()
            .parse()
            .unwrap()
    }

    /// Returns the nanoseconds that the disk needs to store 4 KiB, the least that a
    /// commit can take.
    pub fn flush_time(dir: &Path) -> f64 {
        let path = dir.join("flush");
        let mut file = File::create(&path).unwrap();
        let mut times: [_; 101] = core::array::from_fn(|_| {
            // Most commits do not make their file larger, which would take extra time.
            file.rewind().unwrap();
            let start = Instant::now();
            file.write_all(&[1; 4096]).unwrap();
            file.sync_data().unwrap();
            start.elapsed().as_nanos() as f64
        });
        times.sort_unstable_by(f64::total_cmp);
        std::fs::remove_file(path).unwrap();

        times[50]
    }
}
