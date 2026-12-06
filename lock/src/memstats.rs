//! The daemon's memory by bucket, for the end-to-end test only (feature
//! `test-auth`): the process is not dumpable, so no other process may read
//! its `/proc/PID/smaps` or `fd/`, and malloc's counts are only seen from
//! inside. Asked with `memory` on the daemon's socket (`trim` gives malloc's
//! free memory back first); one line of JSON back.

use std::fmt::Write as _;

/// One reading, as a line of JSON (numbers in kB unless said).
pub fn report() -> String {
    let mut out = String::from("{");
    let rollup = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    for (key, name) in [
        ("Rss:", "rss"),
        ("Pss:", "pss"),
        ("Pss_Anon:", "pss_anon"),
        ("Pss_File:", "pss_file"),
        ("Pss_Shmem:", "pss_shmem"),
        ("Anonymous:", "anonymous"),
        ("Private_Dirty:", "private_dirty"),
        ("AnonHugePages:", "anon_huge"),
    ] {
        let _ = write!(out, "\"{name}\":{},", field(&rollup, key));
    }
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for (key, name) in [
        ("RssAnon:", "rss_anon"),
        ("RssFile:", "rss_file"),
        ("RssShmem:", "rss_shmem"),
        ("VmSize:", "vm_size"),
        ("Threads:", "threads"),
    ] {
        let _ = write!(out, "\"{name}\":{},", field(&status, key));
    }
    let fds = std::fs::read_dir("/proc/self/fd").map(|d| d.count()).unwrap_or(0);
    let _ = write!(out, "\"fds\":{fds},");
    // Mappings by kind: memfds (lavapipe's images and frame buffers, shm
    // pools) by name, the heap, anonymous regions.
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    let (mut memfd_n, mut memfd_kb, mut heap_kb, mut anon_n, mut anon_kb, mut maps_n) = (0u64, 0, 0, 0u64, 0, 0u64);
    let mut by_name: Vec<(String, u64, u64)> = Vec::new();
    for line in maps.lines() {
        maps_n += 1;
        let mut parts = line.split_whitespace();
        let Some(range) = parts.next() else { continue };
        let Some((a, b)) = range.split_once('-') else { continue };
        let (Ok(a), Ok(b)) = (u64::from_str_radix(a, 16), u64::from_str_radix(b, 16)) else {
            continue;
        };
        let kb = (b - a) / 1024;
        let rest = parts.skip(4).collect::<Vec<_>>().join(" ");
        if rest.starts_with("/memfd:") {
            memfd_n += 1;
            memfd_kb += kb;
            let name = rest.trim_end_matches(" (deleted)").to_owned();
            match by_name.iter_mut().find(|(n, _, _)| *n == name) {
                Some(e) => {
                    e.1 += 1;
                    e.2 += kb;
                }
                None => by_name.push((name, 1, kb)),
            }
        } else if rest == "[heap]" {
            heap_kb += kb;
        } else if rest.is_empty() {
            anon_n += 1;
            anon_kb += kb;
        }
    }
    let _ = write!(
        out,
        "\"maps\":{maps_n},\"memfd_maps\":{memfd_n},\"memfd_kb\":{memfd_kb},\"heap_kb\":{heap_kb},\"anon_maps\":{anon_n},\"anon_kb\":{anon_kb},\"memfds\":["
    );
    for (i, (name, n, kb)) in by_name.iter().enumerate() {
        let _ = write!(
            out,
            "{}[\"{}\",{n},{kb}]",
            if i > 0 { "," } else { "" },
            name.replace('"', "'")
        );
    }
    out.push_str("],");
    // The anonymous mappings with the most resident: where they are (glibc's
    // thread arenas are 64 MiB-aligned heaps), how big, how much is resident.
    let smaps = std::fs::read_to_string("/proc/self/smaps").unwrap_or_default();
    let mut anon: Vec<(u64, u64, u64, bool)> = Vec::new();
    let mut current: Option<(u64, u64, bool)> = None;
    for line in smaps.lines() {
        let first = line.split_whitespace().next().unwrap_or("");
        if let Some((a, b)) = first.split_once('-')
            && let (Ok(a), Ok(b)) = (u64::from_str_radix(a, 16), u64::from_str_radix(b, 16))
        {
            let named = line.split_whitespace().nth(5).is_some();
            let exec = line.split_whitespace().nth(1).is_some_and(|p| p.contains('x'));
            current = (!named).then_some((a, (b - a) / 1024, exec));
        } else if let (Some(rss), Some((a, kb, exec))) = (line.strip_prefix("Rss:"), current) {
            let rss: u64 = rss.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0);
            anon.push((a, kb, rss, exec));
        }
    }
    let exec_rss: u64 = anon.iter().filter(|m| m.3).map(|m| m.2).sum();
    anon.sort_by_key(|m| std::cmp::Reverse(m.2));
    let _ = write!(out, "\"anon_exec_rss_kb\":{exec_rss},\"anon_top\":[");
    for (i, (a, kb, rss, exec)) in anon.iter().take(12).enumerate() {
        let _ = write!(
            out,
            "{}[\"{a:x}\",{kb},{rss},{}]",
            if i > 0 { "," } else { "" },
            if *exec { 1 } else { 0 }
        );
    }
    out.push_str("],");
    // SAFETY: mallinfo2 reads malloc's own counters.
    let mi = unsafe { libc::mallinfo2() };
    let _ = write!(
        out,
        "\"malloc_arena_kb\":{},\"malloc_mmap_kb\":{},\"malloc_used_kb\":{},\"malloc_free_kb\":{},\"malloc_top_kb\":{},",
        mi.arena / 1024,
        mi.hblkhd / 1024,
        mi.uordblks / 1024,
        mi.fordblks / 1024,
        mi.keepcost / 1024
    );
    let info = malloc_info();
    let arenas = info.matches("<heap nr=").count();
    let total = info
        .rsplit("<system type=\"current\" size=\"")
        .next()
        .and_then(|s| s.split('"').next())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let _ = write!(out, "\"malloc_arenas\":{arenas},\"malloc_system_kb\":{}", total / 1024);
    out.push('}');
    out
}

/// malloc's free memory given back to the system (`malloc_trim(0)`).
pub fn trim() {
    // SAFETY: plain call into glibc.
    unsafe { libc::malloc_trim(0) };
}

fn field(text: &str, key: &str) -> u64 {
    text.lines()
        .find_map(|l| l.strip_prefix(key))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// glibc's `malloc_info` XML (every arena and the totals).
fn malloc_info() -> String {
    unsafe extern "C" {
        fn malloc_info(options: libc::c_int, stream: *mut libc::FILE) -> libc::c_int;
    }
    let mut buf: *mut libc::c_char = std::ptr::null_mut();
    let mut len: libc::size_t = 0;
    // SAFETY: open_memstream gives a stream writing to a buffer it owns until
    // fclose, after which `buf` holds `len` bytes we free.
    unsafe {
        let stream = libc::open_memstream(&mut buf, &mut len);
        if stream.is_null() {
            return String::new();
        }
        malloc_info(0, stream);
        libc::fclose(stream);
        let text = if buf.is_null() {
            String::new()
        } else {
            String::from_utf8_lossy(std::slice::from_raw_parts(buf.cast::<u8>(), len)).into_owned()
        };
        libc::free(buf.cast());
        text
    }
}
