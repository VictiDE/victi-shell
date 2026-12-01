//! The polkit dialog's state (polkit/logic/dialog.luau), run in Luau as the
//! scene runs it, driven the way scaena's `polkit` service and the lock drive
//! it: what is shown, the queue of requests one at a time, a wrong answer,
//! the lock, and that the field is emptied on every outcome.

use std::path::Path;

use mlua::{Lua, Table};

fn lua() -> Lua {
    let lua = Lua::new();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = std::fs::read_to_string(here.join("../polkit/logic/dialog.luau")).unwrap();
    let module: Table = lua.load(&src).set_name("dialog.luau").eval().unwrap();
    lua.globals().set("dialog", module).unwrap();
    // `v{…}`: a value of the service with its defaults (as scaena says it
    // with no request: secret true, error none); `fx(list)`: the effects as
    // one line.
    lua.load(
        r#"
        s = dialog.new()
        function v(t)
            local d = { ready = true, pending = false, asking = false, message = "", action = "", icon = "",
                        user = "", prompt = "", secret = true, info = "", error = "none" }
            for k, x in pairs(t or {}) do d[k] = x end
            return d
        end
        function fx(list) return table.concat(list, " ") end
        function heard(t) return fx(dialog.heard(s, v(t))) end
        function lock(on) return fx(dialog.lock(s, on)) end
        function send() local go, e = dialog.send(s); return tostring(go) .. ": " .. fx(e) end
        function cancel() local go, e = dialog.cancel(s); return tostring(go) .. ": " .. fx(e) end
        function state() return string.format("shown=%s held=%s nth=%d asking=%s", tostring(s.shown),
            tostring(s.held), s.nth, tostring(s.asking)) end
        "#,
    )
    .exec()
    .unwrap();
    lua
}

fn eval(lua: &Lua, expr: &str) -> String {
    lua.load(expr).eval::<String>().unwrap()
}

const A: &str = r#"pending = true, message = "Authentication is needed to mount the disk", action = "org.freedesktop.udisks2.filesystem-mount", user = "ana""#;
const B: &str = r#"pending = true, message = "Authentication is needed to run a program as root", action = "org.freedesktop.policykit.exec", user = "root""#;

#[test]
fn a_request_is_shown_asked_and_ended() {
    let lua = lua();
    assert_eq!(eval(&lua, "heard{}"), "");
    assert_eq!(eval(&lua, "state()"), "shown=false held=false nth=0 asking=false");
    // The request comes (no prompt yet): the dialog opens, its field empty.
    assert_eq!(eval(&lua, &format!("heard{{{A}}}")), "clear open");
    // PAM asks: the field takes the keyboard.
    assert_eq!(
        eval(&lua, &format!("heard{{{A}, prompt = \"Password: \", asking = true}}")),
        "focus"
    );
    assert_eq!(eval(&lua, "state()"), "shown=true held=false nth=1 asking=true");
    // Enter: the answer goes once, and the field is emptied.
    assert_eq!(eval(&lua, "send()"), "true: clear");
    assert_eq!(eval(&lua, "send()"), "false: clear", "a second Enter sends nothing");
    // Checking, then the request ends (granted): the dialog goes, emptied.
    assert_eq!(eval(&lua, &format!("heard{{{A}, prompt = \"Password: \"}}")), "");
    assert_eq!(eval(&lua, "heard{}"), "clear close");
    assert_eq!(eval(&lua, "state()"), "shown=false held=false nth=0 asking=false");
    assert_eq!(
        eval(&lua, "send()"),
        "false: clear",
        "nothing is sent with nothing shown"
    );
}

#[test]
fn a_wrong_answer_shakes_empties_and_asks_again() {
    let lua = lua();
    eval(&lua, &format!("heard{{{A}}}"));
    eval(&lua, &format!("heard{{{A}, prompt = \"Password: \", asking = true}}"));
    eval(&lua, "send()");
    assert_eq!(
        eval(
            &lua,
            &format!("heard{{{A}, prompt = \"Password: \", error = \"wrong\"}}")
        ),
        "clear shake"
    );
    // polkit's helper asks again: the same request (its prompt never empties).
    assert_eq!(
        eval(
            &lua,
            &format!("heard{{{A}, prompt = \"Password: \", error = \"wrong\", asking = true}}")
        ),
        "focus"
    );
    assert_eq!(eval(&lua, "state()"), "shown=true held=false nth=1 asking=true");
    // The answer clears the error; a second wrong one shakes again.
    eval(&lua, "send()");
    assert_eq!(eval(&lua, &format!("heard{{{A}, prompt = \"Password: \"}}")), "");
    assert_eq!(
        eval(
            &lua,
            &format!("heard{{{A}, prompt = \"Password: \", error = \"wrong\"}}")
        ),
        "clear shake"
    );
    // Three wrong: polkit fails the request, the dialog goes.
    assert_eq!(eval(&lua, "heard{}"), "clear close");
}

#[test]
fn queued_requests_come_one_at_a_time_and_are_counted() {
    let lua = lua();
    eval(&lua, &format!("heard{{{A}}}"));
    eval(&lua, &format!("heard{{{A}, prompt = \"Password: \", asking = true}}"));
    eval(&lua, "send()");
    // A ends and B, which waited, is attended in the same word: the dialog
    // stays, emptied, as the second of the run.
    assert_eq!(eval(&lua, &format!("heard{{{B}}}")), "clear");
    assert_eq!(eval(&lua, "state()"), "shown=true held=false nth=2 asking=false");
    assert_eq!(
        eval(&lua, &format!("heard{{{B}, prompt = \"Password: \", asking = true}}")),
        "focus"
    );
    // A third with the same words as B is still a new one: its prompt is empty again.
    eval(&lua, "send()");
    assert_eq!(eval(&lua, &format!("heard{{{B}}}")), "clear");
    assert_eq!(eval(&lua, "state()"), "shown=true held=false nth=3 asking=false");
    // Cancel: polkit is told, the field emptied; the run ends with the last.
    assert_eq!(eval(&lua, "cancel()"), "true: clear");
    assert_eq!(eval(&lua, "heard{}"), "clear close");
    assert_eq!(eval(&lua, &format!("heard{{{A}}}")), "clear open");
    assert_eq!(eval(&lua, "state()"), "shown=true held=false nth=1 asking=false");
}

#[test]
fn nothing_is_shown_while_locked_and_a_request_waits() {
    let lua = lua();
    // A request open when the session locks: hidden and emptied, held.
    eval(&lua, &format!("heard{{{A}, prompt = \"Password: \", asking = true}}"));
    assert_eq!(eval(&lua, "lock(true)"), "clear close");
    assert_eq!(eval(&lua, "state()"), "shown=false held=true nth=1 asking=true");
    // Nothing goes to polkit from a hidden dialog, nor is it cancelled.
    assert_eq!(eval(&lua, "send()"), "false: clear");
    assert_eq!(eval(&lua, "cancel()"), "false: clear");
    // The unlock shows it again, asking.
    assert_eq!(eval(&lua, "lock(false)"), "open focus");
    assert_eq!(eval(&lua, "state()"), "shown=true held=false nth=1 asking=true");
    // A request that comes while locked waits, unseen, for the unlock.
    eval(&lua, "heard{}");
    assert_eq!(eval(&lua, "lock(true)"), "clear");
    assert_eq!(eval(&lua, &format!("heard{{{B}}}")), "clear");
    assert_eq!(
        eval(&lua, &format!("heard{{{B}, prompt = \"Password: \", asking = true}}")),
        ""
    );
    assert_eq!(eval(&lua, "state()"), "shown=false held=true nth=1 asking=true");
    assert_eq!(eval(&lua, "lock(false)"), "open focus");
    // polkit giving up on it while locked (CancelAuthentication): held no more.
    eval(&lua, "lock(true)");
    assert_eq!(eval(&lua, "heard{}"), "clear");
    assert_eq!(eval(&lua, "state()"), "shown=false held=false nth=0 asking=false");
    assert_eq!(eval(&lua, "lock(false)"), "");
}

#[test]
fn being_the_agent_is_followed() {
    let lua = lua();
    eval(&lua, "heard{ready = false}");
    assert_eq!(eval(&lua, "tostring(s.ready)"), "false");
    eval(&lua, "heard{ready = true}");
    assert_eq!(eval(&lua, "tostring(s.ready)"), "true");
}
