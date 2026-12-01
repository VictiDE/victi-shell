//! The dock's matching of running programs to desktop entries
//! (dock/logic/programs.luau), run in Luau as the scene runs it, against the
//! desktop entries in tests/fixtures/applications read as scaena's `apps`
//! service reports them (`id` from the file's name, `wmclass` from
//! `StartupWMClass=`).

use std::path::Path;

use mlua::{Lua, Table};

fn lua() -> Lua {
    let lua = Lua::new();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = std::fs::read_to_string(here.join("../dock/logic/programs.luau")).unwrap();
    let module: Table = lua.load(&src).set_name("programs.luau").eval().unwrap();
    lua.globals().set("programs", module).unwrap();
    let apps = lua.create_table().unwrap();
    let mut files: Vec<_> = std::fs::read_dir(here.join("tests/fixtures/applications"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let app = lua.create_table().unwrap();
        app.set("id", path.file_stem().unwrap().to_str().unwrap()).unwrap();
        let key = |k: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(&format!("{k}=")))
                .unwrap_or("")
                .to_owned()
        };
        app.set("name", key("Name")).unwrap();
        app.set("icon", key("Icon")).unwrap();
        app.set("wmclass", key("StartupWMClass")).unwrap();
        apps.push(app).unwrap();
    }
    lua.globals().set("apps", apps).unwrap();
    // `items(...)`: the running items as one line each, "KEY ENTRY APP,APP N F".
    lua.load(
        r#"
        idx = programs.index(apps)
        function items(list)
            local out = {}
            for _, g in ipairs(programs.group(idx, list)) do
                out[#out + 1] = string.format("%s %s %s %d %s", g.key, g.entry and g.entry.id or "-",
                    table.concat(g.app_ids, ","), g.n, tostring(g.focused))
            end
            return table.concat(out, " | ")
        end
        function kept(pinned, list)
            local groups = programs.group(idx, list)
            local running_of = programs.match_pinned(idx, groups, pinned)
            local out = {}
            for _, id in ipairs(pinned) do
                local g = running_of[string.lower(id)]
                out[#out + 1] = id .. "=" .. (g and table.concat(g.app_ids, ",") or "-")
            end
            return table.concat(out, " ")
        end
        function w(app, n, focused) return { app_id = app, n = n or 1, focused = focused or false, minimized = 0 } end
        "#,
    )
    .exec()
    .unwrap();
    lua
}

fn eval(lua: &Lua, expr: &str) -> String {
    lua.load(expr).eval::<String>().unwrap()
}

#[test]
fn the_app_ids_of_one_desktop_entry_are_one_item() {
    let lua = lua();
    // A launcher window named after the desktop id and the main window after
    // its StartupWMClass: one item, the windows of both, focused if either is.
    assert_eq!(
        eval(
            &lua,
            r#"items({ w("org.example.Tool"), w("foot"), w("tool-main", 2, true) })"#
        ),
        "desktop:org.example.tool org.example.Tool org.example.Tool,tool-main 3 true | app:foot - foot 1 false"
    );
    // StartupWMClass in another case than the app id, and the desktop id
    // itself: Code and code are Visual Studio Code.
    assert_eq!(
        eval(&lua, r#"items({ w("Code"), w("code", 2) })"#),
        "desktop:code code Code,code 3 false"
    );
    // The id's last part: firefox is org.mozilla.firefox, in any case.
    assert_eq!(
        eval(&lua, r#"items({ w("firefox"), w("org.mozilla.Firefox") })"#),
        "desktop:org.mozilla.firefox org.mozilla.firefox firefox,org.mozilla.Firefox 2 false"
    );
    // Without an entry: the same id but for case is one item, another id another.
    assert_eq!(
        eval(&lua, r#"items({ w("Stub"), w("other"), w("stub") })"#),
        "app:stub - Stub,stub 2 false | app:other - other 1 false"
    );
    // In the order the first of each appeared.
    assert_eq!(
        eval(&lua, r#"items({ w("steam"), w("org.gnome.Nautilus"), w("Steam") })"#),
        "desktop:steam steam steam,Steam 2 false | desktop:org.gnome.nautilus org.gnome.Nautilus org.gnome.Nautilus 1 false"
    );
    assert_eq!(eval(&lua, r#"items({})"#), "");
}

#[test]
fn a_kept_program_is_its_running_item_by_entry_app_id_or_class() {
    let lua = lua();
    // Kept by desktop id: both of its app ids are that kept item.
    assert_eq!(
        eval(
            &lua,
            r#"kept({ "org.example.Tool" }, { w("tool-main"), w("org.example.Tool") })"#
        ),
        "org.example.Tool=tool-main,org.example.Tool"
    );
    // Kept in another case; a kept id not installed, matched by app id.
    assert_eq!(
        eval(&lua, r#"kept({ "CODE", "mpv" }, { w("mpv"), w("Code") })"#),
        "CODE=Code mpv=mpv"
    );
    // Each running item is one kept id at most: the first in the kept order.
    assert_eq!(
        eval(&lua, r#"kept({ "org.mozilla.firefox", "firefox" }, { w("firefox") })"#),
        "org.mozilla.firefox=firefox firefox=-"
    );
    // Not running.
    assert_eq!(eval(&lua, r#"kept({ "steam" }, { w("foot") })"#), "steam=-");
}

#[test]
fn an_app_id_finds_its_entry_by_id_class_or_last_part() {
    let lua = lua();
    let entry = |app: &str| {
        eval(
            &lua,
            &format!(r#"local e = programs.entry_of(idx, "{app}"); return e and e.id or "-""#),
        )
    };
    assert_eq!(entry("org.example.Tool"), "org.example.Tool");
    assert_eq!(entry("TOOL-MAIN"), "org.example.Tool");
    assert_eq!(entry("nautilus"), "org.gnome.Nautilus");
    assert_eq!(entry("Code"), "code");
    assert_eq!(entry("tool"), "org.example.Tool", "the id's last part");
    assert_eq!(entry("example"), "-", "a word of the id that is not its last part");
    assert_eq!(entry(""), "-");
    assert_eq!(
        eval(
            &lua,
            r#"local e = programs.entry_by_id(idx, "ORG.MOZILLA.FIREFOX"); return e and e.name or "-""#
        ),
        "Firefox"
    );
}
