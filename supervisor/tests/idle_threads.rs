//! The supervisor at rest wakes for nothing. zbus connects to a bus on a
//! thread of the `blocking` pool (its unix sockets are connected there); the
//! supervisor asks logind once at start (whether the session is locked, for
//! the polkit dialog), and the session menu, the notifications and Quit ask
//! the buses later. `blocking` 1.7 kept each idle pool thread for good, waking
//! twice a second to look for work (the e2e's `--idle`: 2.1 wake-ups a second
//! on `blocking-1`); held at 1.6, an idle one ends after half a second.
//!
//! In a process of its own (an integration test), so no other test's bus
//! connection keeps a pool thread busy meanwhile.

use std::time::{Duration, Instant};

/// The names of this process's threads.
fn threads() -> Vec<String> {
    let Ok(dir) = std::fs::read_dir("/proc/self/task") else {
        return Vec::new();
    };
    dir.flatten()
        .filter_map(|t| std::fs::read_to_string(t.path().join("comm")).ok())
        .map(|n| n.trim().to_owned())
        .collect()
}

#[test]
fn the_pool_that_connects_to_buses_lets_its_threads_go() {
    if !std::path::Path::new("/proc/self/task").is_dir() {
        return;
    }
    // What zbus does to connect: one task on the pool.
    let on = zbus::block_on(blocking::unblock(|| {
        std::fs::read_to_string("/proc/thread-self/comm")
            .unwrap_or_default()
            .trim()
            .to_owned()
    }));
    assert!(on.starts_with("blocking-"), "the task ran on {on:?}");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let pool: Vec<String> = threads().into_iter().filter(|n| n.starts_with("blocking-")).collect();
        if pool.is_empty() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the pool's threads are still there 5 s after their task, idle: {pool:?} (blocking 1.7 keeps them, each waking twice a second)"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}
