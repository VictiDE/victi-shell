//! What the supervisor's own memory comes to, for `victi-shell msg memory`:
//! malloc's counts (as `scaena host`'s `memory` order says its own), so a
//! soak or a test can tell memory in use from memory malloc keeps free.

/// Bounds malloc for a process that lives as long as the session, as
/// `scaena host` bounds its own (scaena's `platform::bound_malloc`): two
/// arenas, blocks of 1 MiB or more mapped on their own and unmapped when
/// freed, the top of a heap given back past 2 MiB. Called first thing,
/// before any thread; `MALLOC_ARENA_MAX`, `MALLOC_MMAP_THRESHOLD_`,
/// `MALLOC_TRIM_THRESHOLD_` or `GLIBC_TUNABLES` in the environment still win.
///
/// Why (found in a soak run): the supervisor kept tens of MB for the rest of the
/// session after a large output had come and gone, bounded by the largest
/// output seen (8 → 20 MB at a 1920 × 1080 output turned, → 71 MB at
/// 1600 × 900 at scale 2). The wallpaper's thread decodes the picture (a
/// 3840 × 2160 one is 33 MB) and fits it to the output's pixels. Freeing
/// the decoded picture, mapped on its own, raises glibc's thresholds to its
/// size (the mmap threshold to 33 MB, the trim threshold to twice that);
/// from then on the fitted pictures and the scaler's buffers come from the
/// thread's arena and go back to the top of its heap, which `malloc_trim`
/// gives back only past the trim threshold: one thread arena held 36 MB,
/// 36 MB of it free, through every `malloc_trim` (`victi-shell msg memory
/// trim`). With the thresholds fixed they are mapped and unmapped.
pub fn bound() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        let tunables = std::env::var("GLIBC_TUNABLES").unwrap_or_default();
        let unset = |var: &str, tunable: &str| std::env::var_os(var).is_none() && !tunables.contains(tunable);
        // SAFETY: mallopt only sets one of malloc's limits, before any thread.
        unsafe {
            if unset("MALLOC_ARENA_MAX", "arena_max") {
                libc::mallopt(libc::M_ARENA_MAX, 2);
            }
            if unset("MALLOC_MMAP_THRESHOLD_", "mmap_threshold") {
                libc::mallopt(libc::M_MMAP_THRESHOLD, 1 << 20);
            }
            if unset("MALLOC_TRIM_THRESHOLD_", "trim_threshold") {
                libc::mallopt(libc::M_TRIM_THRESHOLD, 2 << 20);
            }
        }
    }
}

/// `in-use N free N mapped N heap N arenas N`, and each arena's size and
/// free bytes; with `trim`, after
/// `malloc_trim` has given malloc's free pages back.
pub fn counts(trim: bool) -> String {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        if trim {
            // SAFETY: malloc_trim only gives back memory nothing holds.
            unsafe {
                libc::malloc_trim(0);
            }
        }
        // SAFETY: mallinfo2 only reads malloc's own counters.
        let m = unsafe { libc::mallinfo2() };
        let mut buf: *mut libc::c_char = std::ptr::null_mut();
        let mut len: libc::size_t = 0;
        // SAFETY: open_memstream allocates the buffer it writes to and hands
        // it over (freed below); malloc_info only writes to the stream.
        let arenas_xml = unsafe {
            let f = libc::open_memstream(&mut buf, &mut len);
            if f.is_null() {
                String::new()
            } else {
                libc::malloc_info(0, f);
                libc::fclose(f);
                let text = std::slice::from_raw_parts(buf as *const u8, len);
                let text = String::from_utf8_lossy(text).into_owned();
                libc::free(buf.cast());
                text
            }
        };
        let heaps = arenas(&arenas_xml);
        format!(
            "malloc in-use {} free {} mapped {} heap {} arenas {}{}",
            m.uordblks,
            m.fordblks,
            m.hblkhd,
            m.arena,
            heaps.len(),
            heaps
                .iter()
                .map(|(nr, current, free)| format!(" · arena {nr} {current} free {free}"))
                .collect::<String>()
        )
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    {
        let _ = trim;
        "malloc counts are not known on this system".to_owned()
    }
}

/// Each arena of `malloc_info`'s XML: its number, the memory it has from the
/// system now, and how much of it is free (its free chunks, fast and not).
fn arenas(xml: &str) -> Vec<(u32, u64, u64)> {
    let attr = |tag: &str, name: &str| -> Option<u64> {
        let at = tag.find(&format!("{name}=\""))? + name.len() + 2;
        tag[at..].split('"').next()?.parse().ok()
    };
    xml.split("<heap nr=\"")
        .skip(1)
        .filter_map(|h| {
            let nr = h.split('"').next()?.parse().ok()?;
            let h = h.split("</heap>").next()?;
            let free: u64 = h
                .split("<total ")
                .skip(1)
                .filter_map(|t| attr(t.split("/>").next()?, "size"))
                .sum();
            let current = h
                .split("<system ")
                .skip(1)
                .find(|t| t.contains("type=\"current\""))
                .and_then(|t| attr(t, "size"))
                .unwrap_or(0);
            Some((nr, current, free))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::picture::{Fit, Image, fit_to};

    /// What this process holds of its own now, kB: private anonymous pages,
    /// resident or swapped (scaena's memory tests read the same).
    fn own_kb() -> u64 {
        let text = std::fs::read_to_string("/proc/self/smaps").unwrap_or_default();
        text.lines()
            .filter_map(|l| {
                let mut w = l.split_whitespace();
                match (w.next(), w.next()) {
                    (Some("Anonymous:" | "Swap:"), Some(kb)) => kb.parse::<u64>().ok(),
                    _ => None,
                }
            })
            .sum()
    }

    /// The wallpaper's work in a process of its own (run by the test
    /// below, with `VICTI_MEMORY_CHILD` set; bounded or not as it says): on
    /// a thread, as the wallpaper's worker, a 3840 × 2160 picture decoded
    /// and let go, then fitted to a 1080 × 1920 output and to a 3200 × 1800
    /// one, each let go; then `malloc_trim`, and what the process holds of
    /// its own said before and after.
    #[test]
    fn child_fits_large_pictures_on_a_thread() {
        let Ok(how) = std::env::var("VICTI_MEMORY_CHILD") else {
            return;
        };
        if how == "bounded" {
            super::bound();
        }
        let before = own_kb();
        std::thread::spawn(|| {
            let source = Image::filled(3840, 2160, [40, 90, 140]);
            for px in [(1080, 1920), (3200, 1800)] {
                let fitted = fit_to(&source, px, Fit::Cover, [0, 0, 0], None);
                std::hint::black_box(&fitted);
            }
            drop(source);
            for px in [(1080, 1920), (3200, 1800)] {
                let source = Image::filled(3840, 2160, [40, 90, 140]);
                drop(source);
                let small = Image::filled(1920, 1080, [1, 2, 3]);
                let fitted = fit_to(&small, px, Fit::Cover, [0, 0, 0], None);
                std::hint::black_box(&fitted);
            }
        })
        .join()
        .unwrap();
        let _ = super::counts(true);
        println!("OWN {before} {}", own_kb());
    }

    /// Found in a soak run: after the wallpaper's thread has decoded a large picture
    /// and fitted it to large outputs, the supervisor gives the memory back
    /// (`bound`): within 8 MB of what it held before. Without the bound, the
    /// same work keeps tens of MB in the thread's arena through
    /// `malloc_trim` (asserted too: the cause, still there in glibc).
    #[test]
    fn large_pictures_fitted_on_a_thread_are_given_back() {
        if std::env::var_os("VICTI_MEMORY_CHILD").is_some() {
            return;
        }
        #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
        return;
        let held = |how: &str| -> (u64, u64) {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "memory::tests::child_fits_large_pictures_on_a_thread",
                    "--exact",
                    "--nocapture",
                    "--test-threads",
                    "1",
                ])
                .env("VICTI_MEMORY_CHILD", how)
                .env_remove("MALLOC_ARENA_MAX")
                .env_remove("MALLOC_MMAP_THRESHOLD_")
                .env_remove("MALLOC_TRIM_THRESHOLD_")
                .env_remove("GLIBC_TUNABLES")
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout);
            let line = text
                .lines()
                .find_map(|l| l.split_once("OWN ").map(|(_, n)| n))
                .unwrap_or_else(|| panic!("the child said nothing: {text}"));
            let mut w = line.split_whitespace().map(|n| n.parse::<u64>().unwrap());
            (w.next().unwrap(), w.next().unwrap())
        };
        let (before, after) = held("bounded");
        println!("bounded: {} → {} kB", before, after);
        assert!(
            after <= before + 8 * 1024,
            "the pictures' memory was kept: {before} → {after} kB"
        );
        let (before, after) = held("glibc");
        println!("glibc's defaults: {} → {} kB", before, after);
        assert!(
            after > before + 16 * 1024,
            "glibc's defaults no longer keep it ({before} → {after} kB): the bound may not be needed"
        );
    }

    #[test]
    fn the_arenas_are_read_from_malloc_info() {
        let xml = r#"<malloc version="1">
<heap nr="0">
<sizes>
<size from="17" to="32" total="64" count="2"/>
</sizes>
<total type="fast" count="2" size="64"/>
<total type="rest" count="3" size="4096"/>
<system type="current" size="135168"/>
<system type="max" size="135168"/>
<aspace type="total" size="135168"/>
</heap>
<heap nr="1">
<sizes>
</sizes>
<total type="fast" count="0" size="0"/>
<total type="rest" count="1" size="30000000"/>
<system type="current" size="33554432"/>
<system type="max" size="33554432"/>
</heap>
<total type="fast" count="2" size="64"/>
</malloc>"#;
        assert_eq!(
            super::arenas(xml),
            vec![(0, 135168, 4160), (1, 33554432, 30000000)]
        );
    }
}
