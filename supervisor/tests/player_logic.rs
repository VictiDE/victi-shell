//! The player's sums and decisions (player/logic/core.luau), run in Luau as
//! the scene runs them: the clock's words, where a seek goes, the volume's
//! steps, opening and closing, what is asked for lyrics and nothing more,
//! the supervisor's answer as rows, and the line being sung.

use std::path::Path;

use mlua::{Lua, Table};

fn lua() -> Lua {
    let lua = Lua::new();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = std::fs::read_to_string(here.join("../player/logic/core.luau")).unwrap();
    let module: Table = lua.load(&src).set_name("core.luau").eval().unwrap();
    lua.globals().set("core", module).unwrap();
    lua.load(
        r#"
        function show(v)
            if v == nil then return "nil" end
            if type(v) == "number" then
                if v == math.floor(v) then return string.format("%d", v) end
                return string.format("%.4g", v)
            end
            if type(v) ~= "table" then return tostring(v) end
            local keys = {}
            for k in pairs(v) do keys[#keys + 1] = k end
            table.sort(keys, function(a, b) return tostring(a) < tostring(b) end)
            local out = {}
            for _, k in ipairs(keys) do out[#out + 1] = tostring(k) .. "=" .. show(v[k]) end
            return "{" .. table.concat(out, " ") .. "}"
        end
        "#,
    )
    .exec()
    .unwrap();
    lua
}

fn eval(lua: &Lua, expr: &str) -> String {
    lua.load(format!("return show({expr})")).eval::<String>().unwrap()
}

#[test]
fn the_clock_writes_seconds_as_a_player_does() {
    let lua = lua();
    for (s, want) in [
        ("0", "0:00"),
        ("7.9", "0:07"),
        ("67", "1:07"),
        ("599.99", "9:59"),
        ("3727", "1:02:07"),
        ("-42.9", "-0:42"),
        ("0/0", "0:00"),
        ("math.huge", "0:00"),
        ("nil", "0:00"),
    ] {
        assert_eq!(eval(&lua, &format!("core.clock({s})")), want, "{s}");
    }
}

#[test]
fn a_seek_stays_inside_the_song() {
    let lua = lua();
    assert_eq!(eval(&lua, "core.seek_target(0.5, 200)"), "100");
    assert_eq!(eval(&lua, "core.seek_target(1, 200)"), "199", "short of the very end");
    assert_eq!(eval(&lua, "core.seek_target(-0.2, 200)"), "0");
    assert_eq!(
        eval(&lua, "core.seek_target(0.5, 0)"),
        "nil",
        "no length, nothing to seek in"
    );
    assert_eq!(eval(&lua, "core.step_target(198, 5, 200)"), "199");
    assert_eq!(eval(&lua, "core.step_target(3, -5, 200)"), "0");
    assert_eq!(
        eval(&lua, "core.step_target(10, 5, 0)"),
        "15",
        "no length: only above 0"
    );
    assert_eq!(eval(&lua, "core.step_target(42.5, 0, 200)"), "42.5");
}

#[test]
fn the_volume_moves_on_whole_steps() {
    let lua = lua();
    for (v, d, want) in [
        ("0.62", "0.05", "0.65"),
        ("0.62", "-0.05", "0.6"),
        ("0.65", "0.05", "0.7"),
        ("0.7", "-0.05", "0.65"),
        ("0.98", "0.05", "1"),
        ("0.02", "-0.05", "0"),
        ("1", "0.05", "1"),
        ("0.5", "0.1", "0.6"),
        ("0.4", "0", "0.4"),
    ] {
        assert_eq!(eval(&lua, &format!("core.volume_step({v}, {d})")), want, "{v} {d}");
    }
}

#[test]
fn opening_and_closing_and_the_output_it_stays_on() {
    let lua = lua();
    lua.load(
        r#"
        s = { shown = false, where = "" }
        function go(order, here, current) s = core.reduce(s, order, here, current); return show(s) end
        "#,
    )
    .exec()
    .unwrap();
    assert_eq!(eval(&lua, r#"go("open", "", "DP-1")"#), "{shown=true where=DP-1}");
    // Open on DP-1, an order to open it again from elsewhere does not move it.
    assert_eq!(eval(&lua, r#"go("open", "", "DP-2")"#), "{shown=true where=DP-1}");
    assert_eq!(
        eval(&lua, r#"go("open_here", "DP-2", "DP-2")"#),
        "{shown=true where=DP-1}"
    );
    assert_eq!(eval(&lua, r#"go("toggle", "", "DP-2")"#), "{shown=false where=DP-1}");
    assert_eq!(eval(&lua, r#"go("toggle", "", "DP-2")"#), "{shown=true where=DP-2}");
    assert_eq!(
        eval(&lua, r#"go("toggle_here", "HDMI-A-1", "DP-2")"#),
        "{shown=false where=DP-2}"
    );
    assert_eq!(
        eval(&lua, r#"go("toggle_here", "HDMI-A-1", "DP-2")"#),
        "{shown=true where=HDMI-A-1}"
    );
    assert_eq!(eval(&lua, r#"go("gone", "", "DP-2")"#), "{shown=false where=HDMI-A-1}");
    // A place with no name (a bar without a window manager): where the person is.
    assert_eq!(eval(&lua, r#"go("open_here", "", "DP-2")"#), "{shown=true where=DP-2}");
    assert_eq!(eval(&lua, r#"go("close")"#), "{shown=false where=DP-2}");
    assert_eq!(eval(&lua, r#"go("nonsense")"#), "{shown=false where=DP-2}");
}

#[test]
fn only_the_artist_title_album_and_length_are_asked_for_lyrics() {
    let lua = lua();
    assert_eq!(
        eval(
            &lua,
            r#"core.lyrics_question({ artist = " A ", title = "T", album = "L", length = 199.6, art = "/home/me/c.png",
                                      player = "org.mpris.MediaPlayer2.x", position = 12, players = {} })"#
        ),
        "{album=L artist=A length=200 title=T}"
    );
    assert_eq!(eval(&lua, r#"core.lyrics_question({ title = "  " })"#), "nil");
    assert_eq!(eval(&lua, "core.lyrics_question(nil)"), "nil");
    assert_eq!(
        eval(&lua, r#"core.lyrics_question({ title = "T", length = -1 })"#),
        "{album= artist= length=0 title=T}"
    );
    assert_eq!(
        eval(
            &lua,
            r#"core.track_key({ artist = "A", title = "T", album = "L", length = 200 })"#
        ),
        "A\nT\nL\n200"
    );
}

#[test]
fn the_answer_becomes_the_rows_of_the_model() {
    let lua = lua();
    assert_eq!(
        eval(
            &lua,
            r#"core.lyrics_rows({ state = "synced", lines = { { t = 1.5, text = "a" }, { t = 3, text = "" } } })"#
        ),
        "{mode=synced rows={1={gap=false t=1.5 words=a} 2={gap=true t=3 words=}}}"
    );
    assert_eq!(
        eval(
            &lua,
            r#"core.lyrics_rows({ state = "plain", lines = { { t = 4, text = "x" } } })"#
        ),
        "{mode=plain rows={1={gap=false t=-1 words=x}}}"
    );
    for (answer, mode) in [
        (r#"{ state = "off" }"#, "off"),
        (r#"{ state = "loading" }"#, "loading"),
        (r#"{ state = "missing" }"#, "missing"),
        (r#"{ state = "synced", lines = {} }"#, "missing"),
        (r#"{ state = "who knows" }"#, "missing"),
        ("42", "missing"),
    ] {
        assert_eq!(
            eval(&lua, &format!("core.lyrics_rows({answer}).mode")),
            mode,
            "{answer}"
        );
    }
    lua.load(
        r#"
        many = {}
        for i = 1, 300 do many[i] = { t = i, text = tostring(i) } end
        "#,
    )
    .exec()
    .unwrap();
    assert_eq!(
        eval(&lua, r#"#core.lyrics_rows({ state = "synced", lines = many }).rows"#),
        "120"
    );
}

#[test]
fn the_line_being_sung_is_the_last_that_started_a_little_early() {
    let lua = lua();
    lua.load(
        r#"
        rows = core.lyrics_rows({ state = "synced", lines = { { t = 5, text = "a" }, { t = 10, text = "b" }, { t = 20, text = "c" } } }).rows
        plain = core.lyrics_rows({ state = "plain", lines = { { text = "a" }, { text = "b" } } }).rows
        "#,
    )
    .exec()
    .unwrap();
    for (pos, want) in [
        ("0", "-1"),
        ("4.7", "-1"),
        ("4.8", "0"),
        ("9.9", "1"),
        ("15", "1"),
        ("19.75", "2"),
        ("500", "2"),
    ] {
        assert_eq!(eval(&lua, &format!("core.line_at(rows, {pos})")), want, "{pos}");
    }
    assert_eq!(eval(&lua, "core.line_at(plain, 30)"), "-1");
    assert_eq!(eval(&lua, "core.line_at({}, 30)"), "-1");
}

#[test]
fn which_player_is_which() {
    let lua = lua();
    lua.load(
        r#"
        ps = { { id = "org.mpris.MediaPlayer2.a", name = "A" }, { id = "org.mpris.MediaPlayer2.b", name = "B" },
               { id = "org.mpris.MediaPlayer2.c", name = "C" } }
        "#,
    )
    .exec()
    .unwrap();
    assert_eq!(eval(&lua, r#"core.player_index(ps, "org.mpris.MediaPlayer2.b")"#), "1");
    assert_eq!(eval(&lua, r#"core.player_index(ps, "")"#), "-1");
    assert_eq!(
        eval(&lua, r#"core.next_player(ps, "org.mpris.MediaPlayer2.c", 1)"#),
        "org.mpris.MediaPlayer2.a"
    );
    assert_eq!(
        eval(&lua, r#"core.next_player(ps, "org.mpris.MediaPlayer2.a", -1)"#),
        "org.mpris.MediaPlayer2.c"
    );
    assert_eq!(eval(&lua, r#"core.next_player({ ps[1] }, "x", 1)"#), "nil");
}
