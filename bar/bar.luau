-- The bar's logic. It only reports: the time, the calendar's month, the
-- window manager's state for this monitor, the tray and its menus, which
-- status services answer. Nothing here draws or places anything.
--
-- What the bar asks of the rest of the shell goes into the live text
-- `shell.req` as one line, "SEQ TARGET WORDS…": the supervisor follows that
-- text and carries it out (see `Shell::bar_request` in supervisor/src/shell.rs). SEQ makes two
-- equal requests in a row two changes.

local seq = 0
local function request(target, ...)
    seq += 1
    local words = { tostring(seq), target }
    for _, w in ipairs({ ... }) do
        words[#words + 1] = tostring(w)
    end
    text["shell.req"] = table.concat(words, " ")
end

local shell = { request = request }

require("logic/clock")(shell)
require("logic/wm")(shell)
require("logic/tray")(shell)
require("logic/status")(shell)
require("logic/media")(shell)
require("logic/sheets")(shell)
require("logic/plugins")(shell)

on("bell_press", function()
    request("notifications", "centre")
end)

on("session_press", function()
    request("session", "menu")
end)

-- The night light: on or off for the moment (the supervisor's own).
on("night_press", function()
    request("night", "toggle")
end)

-- The keyboard layout: the next one, for every client (metator switches it).
on("kbd_press", function()
    request("wm", "switch-layout", "next")
end)

-- The on-screen display, when it drops out of this bar's centre island: the
-- display's scene (osd/osd.luau) says what to show, one line a change,
-- "SEQ ON KIND LEVEL QUIET VALUE…" (ON 1 or 0, QUIET 1 or 0, VALUE the rest
-- of the line). If it stops talking (it was restarted), what it showed goes
-- after a while all the same.
local LABELS = {
    volume = "Volume",
    mic = "Microphone",
    brightness = "Brightness",
    layout = "Keyboard layout",
    caps = "Caps Lock",
    num = "Num Lock",
}
local osd_timer = nil
local function osd_line(line)
    if line == nil or line == "" then
        return
    end
    local on_, kind, level, quiet, value = string.match(line, "^%d+ ([01]) (%a+) ([%d%.]+) ([01]) ?(.*)$")
    if on_ == nil then
        on_ = string.match(line, "^%d+ ([01])$")
        if on_ == nil then
            log("osd.line not understood:", line)
            return
        end
    end
    if kind ~= nil and LABELS[kind] ~= nil then
        fact["osd.kind"] = kind
        fact["osd.level"] = tonumber(level) or 0
        fact["osd.quiet"] = quiet == "1"
        text["osd.value"] = value or ""
        text["osd.label"] = LABELS[kind]
    end
    fact["osd.on"] = on_ == "1"
    if osd_timer then
        cancel(osd_timer)
        osd_timer = nil
    end
    if on_ == "1" then
        osd_timer = after(10000, function()
            osd_timer = nil
            fact["osd.on"] = false
        end)
    end
end
on("text:osd.line", osd_line)

-- Enter (or Space) on a stop. The clock's (11) and the network's (20) are
-- the scene's own rules.
on("activate", function(stop)
    if stop == nil or stop < 0 then
        return
    end
    if stop <= 9 then
        shell.go_workspace(stop)
    elseif stop == 10 then
        request("wm", "toggle-mode")
    elseif stop >= 12 and stop <= 19 then
        shell.tray_activate(stop - 12)
    elseif stop == 21 then
        sys.call("audio.mute")
    elseif stop == 22 then
        request("notifications", "centre")
    elseif stop == 23 then
        request("session", "menu")
    elseif stop == 24 then
        request("wm", "switch-layout", "next")
    elseif stop == 25 then
        request("night", "toggle")
    elseif stop == 26 then
        shell.media_toggle()
    end
end)
