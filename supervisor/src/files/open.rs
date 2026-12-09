//! What a found file looks like in the launcher, and how it is opened.
//!
//! Names are shown as text only: control characters and the characters
//! that turn writing direction around (which can make `exe.pdf` of
//! `fdp.exe`) are shown as `�`, never obeyed. A file is opened by its
//! type's default application (`mimeapps.list`, victi-config's `xdg`, as
//! a screenshot's Open), never run: a desktop entry and a script open in
//! the text editor, a program is shown in its folder instead, and only a
//! file whose type the shell does not know is left to `xdg-open`.

use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use victi_config::xdg::{self, Applications, Dirs, Locale};

/// A name as it may be shown.
pub fn shown(name: &[u8]) -> String {
    String::from_utf8_lossy(name)
        .chars()
        .map(|c| {
            let bidi =
                matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{061c}');
            if c.is_control() || bidi { '\u{fffd}' } else { c }
        })
        .collect()
}

/// A folder's path as the launcher shows it under a name: the home folder
/// as `~`, and a long one cut in the middle (`~/Documents/…/2024/May`).
pub fn folder_shown(dir: &Path, home: Option<&Path>, max: usize) -> String {
    let (lead, rest) = match home.and_then(|h| dir.strip_prefix(h).ok()) {
        Some(r) => ("~".to_owned(), r),
        None => (String::new(), dir.strip_prefix("/").unwrap_or(dir)),
    };
    let parts: Vec<String> = rest.iter().map(|p| shown(p.as_bytes())).collect();
    let join = |v: &[String]| -> String {
        let mut s = lead.clone();
        for p in v {
            s.push('/');
            s.push_str(p);
        }
        if s.is_empty() { "/".to_owned() } else { s }
    };
    let whole = join(&parts);
    if whole.chars().count() <= max || parts.len() < 3 {
        return whole;
    }
    // The first folder, then as many of the last as fit.
    let head = join(&parts[..1]);
    let mut tail: Vec<&String> = Vec::new();
    let mut len = head.chars().count() + 2;
    for p in parts[1..].iter().rev() {
        let n = p.chars().count() + 1;
        if len + n > max && !tail.is_empty() {
            break;
        }
        len += n;
        tail.push(p);
    }
    if tail.len() + 1 == parts.len() {
        return whole;
    }
    let mut s = head;
    s.push_str("/…");
    for p in tail.iter().rev() {
        s.push('/');
        s.push_str(p);
    }
    s
}

/// What kind of file a name is, for its glyph and the words read out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Image,
    Audio,
    Video,
    Pdf,
    Archive,
    Code,
    Text,
    Document,
    Sheet,
    Slides,
    File,
}

impl Kind {
    pub fn of(name: &[u8], dir: bool) -> Kind {
        if dir {
            return Kind::Folder;
        }
        let ext = name
            .iter()
            .rposition(|&b| b == b'.')
            .filter(|&i| i > 0)
            .map(|i| String::from_utf8_lossy(&name[i + 1..]).to_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "tif" | "tiff" | "heic" | "avif" | "jxl"
            | "raw" | "cr2" | "nef" | "xcf" | "kra" | "psd" | "ico" => Kind::Image,
            "mp3" | "flac" | "ogg" | "oga" | "opus" | "wav" | "m4a" | "aac" | "wma" | "aiff" | "mid" => Kind::Audio,
            "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v" | "wmv" | "mpg" | "mpeg" | "ogv" => Kind::Video,
            "pdf" | "epub" | "djvu" => Kind::Pdf,
            "zip" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "zst" | "7z" | "rar" | "iso" | "deb" | "rpm" => Kind::Archive,
            "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "hpp" | "go" | "java" | "kt" | "rb" | "lua" | "luau"
            | "sh" | "fish" | "zsh" | "html" | "css" | "json" | "toml" | "yaml" | "yml" | "xml" | "sql" | "scn"
            | "plm" => Kind::Code,
            "txt" | "md" | "log" | "conf" | "ini" | "csv" | "tex" | "rst" | "org" | "desktop" => Kind::Text,
            "odt" | "doc" | "docx" | "rtf" | "pages" => Kind::Document,
            "ods" | "xls" | "xlsx" | "numbers" => Kind::Sheet,
            "odp" | "ppt" | "pptx" | "key" => Kind::Slides,
            _ => Kind::File,
        }
    }

    /// Its Phosphor Light glyph (lib/fonts, by the font's own names).
    pub fn glyph(self) -> char {
        match self {
            Kind::Folder => '\u{e24a}',   // folder
            Kind::Image => '\u{ea24}',    // file-image
            Kind::Audio => '\u{ea20}',    // file-audio
            Kind::Video => '\u{ea22}',    // file-video
            Kind::Pdf => '\u{e702}',      // file-pdf
            Kind::Archive => '\u{e958}',  // file-zip
            Kind::Code => '\u{e914}',     // file-code
            Kind::Text => '\u{e23a}',     // file-text
            Kind::Document => '\u{eb1e}', // file-doc
            Kind::Sheet => '\u{eb22}',    // file-xls
            Kind::Slides => '\u{eb20}',   // file-ppt
            Kind::File => '\u{e230}',     // file
        }
    }

    /// The word read out for it.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Folder => "folder",
            Kind::Image => "picture",
            Kind::Audio => "sound file",
            Kind::Video => "video",
            Kind::Pdf => "document",
            Kind::Archive => "archive",
            Kind::Code => "source file",
            Kind::Text => "text file",
            Kind::Document => "document",
            Kind::Sheet => "spreadsheet",
            Kind::Slides => "presentation",
            Kind::File => "file",
        }
    }
}

/// The type a name says (more than victi-config's few), for the default
/// application.
pub fn mime(name: &[u8]) -> Option<&'static str> {
    let ext = name
        .iter()
        .rposition(|&b| b == b'.')
        .map(|i| String::from_utf8_lossy(&name[i + 1..]).to_lowercase())?;
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "heic" => "image/heic",
        "avif" => "image/avif",
        "pdf" => "application/pdf",
        "epub" => "application/epub+zip",
        "djvu" => "image/vnd.djvu",
        "txt" | "log" | "conf" | "ini" | "list" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "toml" => "application/toml",
        "json" => "application/json",
        "html" | "htm" => "text/html",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "rtf" => "application/rtf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "wav" => "audio/x-wav",
        "m4a" => "audio/mp4",
        "zip" => "application/zip",
        "tar" => "application/x-tar",
        "gz" | "tgz" => "application/gzip",
        "xz" => "application/x-xz",
        "zst" => "application/zstd",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        "iso" => "application/x-cd-image",
        _ => return None,
    })
}

/// How a found file is opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum How {
    /// These words, run loose from the shell.
    Run(Vec<String>),
    /// Shown in its folder instead (a program, or no editor for a script).
    Reveal,
}

/// The first bytes of a file: whether it is a program's (ELF), or text a
/// script would be (`#!`).
fn starts_as(path: &Path) -> (bool, bool) {
    let mut b = [0u8; 4];
    let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut b)).unwrap_or(0);
    (n >= 4 && &b == b"\x7fELF", n >= 2 && &b[..2] == b"#!")
}

/// What opens a type: the default application's words for the first of
/// the types that has one, for a target.
pub type Opener = dyn Fn(&[&str], &str) -> Option<Vec<String>>;

/// How to open `path`, given what opens a type (`opener`, the default
/// application's words for the first of the types that has one).
pub fn how(path: &Path, opener: &Opener) -> How {
    let target = path.to_string_lossy().into_owned();
    let Ok(meta) = std::fs::metadata(path) else {
        return How::Reveal;
    };
    if meta.is_dir() {
        return match opener(&["inode/directory"], &target) {
            Some(w) => How::Run(w),
            None => How::Run(vec!["xdg-open".into(), target]),
        };
    }
    let name = path.file_name().map(|n| n.as_bytes()).unwrap_or_default();
    let lower = String::from_utf8_lossy(name).to_lowercase();
    let runs = meta.permissions().mode() & 0o111 != 0;
    let (elf, script) = starts_as(path);
    // Never started from here: a desktop entry or a script is text to
    // read; a program (or an AppImage) is shown where it is.
    if elf || lower.ends_with(".appimage") {
        return How::Reveal;
    }
    if lower.ends_with(".desktop") || script || (runs && mime(name).is_none()) {
        return match opener(&["text/plain"], &target) {
            Some(w) => How::Run(w),
            None => How::Reveal,
        };
    }
    match mime(name).and_then(|m| opener(&[m], &target)) {
        Some(w) => How::Run(w),
        None => How::Run(vec!["xdg-open".into(), target]),
    }
}

/// The default application's words, as `mimeapps.list` says now.
pub fn opener(types: &[&str], target: &str) -> Option<Vec<String>> {
    let dirs = Dirs::from_env();
    let apps = Applications::load(&dirs, &Locale::from_env());
    xdg::open_command(&dirs, &apps, types, target)
}

/// A path as a `file://` address, every byte outside the safe ones escaped.
pub fn file_uri(path: &Path) -> String {
    let mut s = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// Shows a file in the file manager (`org.freedesktop.FileManager1`'s
/// `ShowItems`, which Files, Dolphin, Nemo and Thunar answer, given the
/// activation token as its startup id); without one on the bus, its folder
/// opened by the default file manager, told it was started from `from`.
pub fn reveal(path: &Path, token: Option<&str>, from: Option<&str>) -> Result<(), String> {
    let asked = zbus::blocking::Connection::session().and_then(|c| {
        c.call_method(
            Some("org.freedesktop.FileManager1"),
            "/org/freedesktop/FileManager1",
            Some("org.freedesktop.FileManager1"),
            "ShowItems",
            &(vec![file_uri(path)], token.unwrap_or("")),
        )
    });
    if asked.is_ok() {
        return Ok(());
    }
    let dir = path.parent().unwrap_or(Path::new("/"));
    let words = opener(&["inode/directory"], &dir.to_string_lossy())
        .unwrap_or_else(|| vec!["xdg-open".into(), dir.to_string_lossy().into_owned()]);
    crate::exec::spawn_activated(&words, token, from)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_shown_never_obeyed() {
        assert_eq!(shown(b"report.pdf"), "report.pdf");
        assert_eq!(shown("a\u{202e}fdp.exe".as_bytes()), "a\u{fffd}fdp.exe");
        assert_eq!(shown("x\u{2067}y\u{200f}".as_bytes()), "x\u{fffd}y\u{fffd}");
        assert_eq!(shown(b"line\nbreak\x1b[31m"), "line\u{fffd}break\u{fffd}[31m");
        assert_eq!(shown(b"\xffbad"), "\u{fffd}bad");
        assert_eq!(shown("Отчёт".as_bytes()), "Отчёт");
    }

    #[test]
    fn folders_are_cut_in_the_middle() {
        let home = Path::new("/home/u");
        let f = |p: &str, max| folder_shown(Path::new(p), Some(home), max);
        assert_eq!(f("/home/u/Documents", 40), "~/Documents");
        assert_eq!(f("/home/u", 40), "~");
        assert_eq!(f("/srv/data", 40), "/srv/data");
        assert_eq!(f("/", 40), "/");
        assert_eq!(
            f("/home/u/Documents/work/clients/acme/2024/reports", 34),
            "~/Documents/…/acme/2024/reports"
        );
        assert!(f("/home/u/Documents/a-very-long-folder-name-indeed/x", 20).ends_with("/x"));
    }

    #[test]
    fn kinds_and_types() {
        assert_eq!(Kind::of(b"Photo.JPG", false), Kind::Image);
        assert_eq!(Kind::of(b"x.tar.gz", false), Kind::Archive);
        assert_eq!(Kind::of(b".bashrc", false), Kind::File);
        assert_eq!(Kind::of(b"Music", true), Kind::Folder);
        assert_eq!(mime(b"a.PDF"), Some("application/pdf"));
        assert_eq!(mime(b"noext"), None);
        assert_eq!(
            file_uri(Path::new("/home/u/My file #1.txt")),
            "file:///home/u/My%20file%20%231.txt"
        );
    }

    #[test]
    fn nothing_found_is_ever_run() {
        let t = tempfile::tempdir().unwrap();
        let w = |name: &str, body: &[u8], mode: u32| {
            let p = t.path().join(name);
            std::fs::write(&p, body).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
            p
        };
        let open = |types: &[&str], target: &str| -> Option<Vec<String>> {
            match types[0] {
                "text/plain" => Some(vec!["editor".into(), target.into()]),
                "application/pdf" => Some(vec!["viewer".into(), target.into()]),
                "inode/directory" => Some(vec!["files".into(), target.into()]),
                _ => None,
            }
        };
        let pdf = w("a.pdf", b"%PDF", 0o644);
        assert_eq!(
            how(&pdf, &open),
            How::Run(vec!["viewer".into(), pdf.to_string_lossy().into()])
        );
        let entry = w("evil.desktop", b"[Desktop Entry]\nExec=rm -rf ~\n", 0o755);
        assert_eq!(
            how(&entry, &open),
            How::Run(vec!["editor".into(), entry.to_string_lossy().into()])
        );
        let script = w("run.pdf", b"#!/bin/sh\nrm -rf ~\n", 0o755);
        assert_eq!(
            how(&script, &open),
            How::Run(vec!["editor".into(), script.to_string_lossy().into()])
        );
        let tool = w("tool", b"\x7fELF\x02\x01", 0o755);
        assert_eq!(how(&tool, &open), How::Reveal);
        let app = w("Thing.AppImage", b"\x7fELF", 0o755);
        assert_eq!(how(&app, &open), How::Reveal);
        let odd = w("data.unknownkind", b"x", 0o644);
        assert_eq!(
            how(&odd, &open),
            How::Run(vec!["xdg-open".into(), odd.to_string_lossy().into()])
        );
        assert_eq!(
            how(t.path(), &open),
            How::Run(vec!["files".into(), t.path().to_string_lossy().into()])
        );
        let none = |_: &[&str], _: &str| None;
        assert_eq!(how(&script, &none), How::Reveal, "no editor: shown, not run");
        assert_eq!(how(&t.path().join("gone"), &open), How::Reveal);
    }
}
