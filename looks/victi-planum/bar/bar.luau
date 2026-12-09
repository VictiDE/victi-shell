-- Planum's panel: its logic. It reports and asks; the scene draws.
--
-- What the panel asks of the rest of the shell goes into the live text
-- `shell.req` as one line, "SEQ TARGET WORDS…", which the supervisor
-- carries out (victi-shell's `Shell::bar_request`): window manager actions
-- by name (a window's by its id), the notification centre, Settings on a
-- page, the session's actions, keeping a program on the panel. SEQ makes
-- two equal requests in a row two changes.
--
-- The pieces, each in logic/: the clock and the calendar, the task buttons
-- and the workspaces, the tray, the indicators, the cards (what opens from
-- the panel: built from rows of data), the application menu. The desktop's
-- menu is a card too, opened where the wallpaper was pressed (below).

-- The supervisor sees the text as it is at the end of a frame: two requests
-- written in one frame would be one, so they go out one by one, 50 ms apart.
local seq = 0
local queue = {}
local pumping = false
local function pump()
    local line = table.remove(queue, 1)
    if line == nil then
        pumping = false
        return
    end
    text["shell.req"] = line
    after(50, pump)
end

local function request(target, ...)
    seq += 1
    local words = { tostring(seq), target }
    for _, w in ipairs({ ... }) do
        words[#words + 1] = tostring(w)
    end
    queue[#queue + 1] = table.concat(words, " ")
    if not pumping then
        pumping = true
        pump()
    end
end

local shell = { request = request }

-- The edge the panel runs along, as its option says (`pl_edge`: the
-- surface's anchor).
local function edge()
    local want = if fact["opt.position"] == "top" then "top" else "bottom"
    if fact.pl_edge ~= want then
        fact.pl_edge = want
    end
end
edge()
on("fact:opt.position", edge)

require("logic/cards")(shell)
require("logic/clock")(shell)
require("logic/tasks")(shell)
require("logic/tray")(shell)
require("logic/indicators")(shell)
require("logic/menu")(shell)

-- The calendar opens on this month.
on("cal_toggle", function()
    if shell.open_pop("cal") then
        shell.cal_reset()
    end
end)

-- The desktop's menu: a right press on the wallpaper of this output (its
-- scene tells this one where), as a card at that point.
shell.card("desk", {
    width = 240,
    title = "Desktop",
    menu = true,
    rows = function()
        return {
            { kind = 7, label = "Change wallpaper…", act = "appearance" },
            { kind = 7, label = "Arrange displays…", act = "displays" },
            { kind = 4 },
            { kind = 7, label = "Desktop settings…", act = "" },
        }
    end,
    press = function(r)
        shell.close_pop()
        if r.act == "" then
            shell.request("settings")
        else
            shell.request("settings", r.act)
        end
    end,
})

on("desk_menu", function(v)
    v = math.floor(v or 0)
    shell.open_card("desk", true, { x = v // 10000, y = v % 10000 })
end)

-- The tooltip: what is under the pointer, by where it is (100 + i an
-- indicator, 200 + k a tray item, 300 + t a task).
local function short(s)
    s = s or ""
    if #s > 90 then
        s = string.sub(s, 1, 88) .. "…"
    end
    return s
end

on("tip_for", function(code)
    local words = nil
    if code >= 300 then
        words = shell.task_tip and shell.task_tip(code - 300)
    elseif code >= 200 then
        words = shell.tray_tip and shell.tray_tip(code - 200)
    elseif code >= 100 then
        words = shell.indicator_tip and shell.indicator_tip(code - 100)
    end
    if words == nil or words == "" or fact.pop ~= "none" then
        fact.tip_on = false
        return
    end
    text.tip_text = short(words)
    fact.tip_on = true
end)

on("tip_off", function()
    fact.tip_on = false
end)
