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
    end
end)
