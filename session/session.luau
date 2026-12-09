-- The session menu's logic: which tile the keys reach, the asking, the
-- countdown, and the requests to the supervisor ("SEQ refresh",
-- "SEQ check ACTION", "SEQ do ACTION [force]", "SEQ settings" in
-- `session.req`).
--
-- Actions by number, as the scene and the supervisor count them:
-- 0 lock, 1 log out, 2 suspend, 3 hibernate, 4 restart, 5 power off; and
-- 6 Settings, which is not an action of the session's (it starts
-- victi-settings) and comes first in the row.

local WORDS = { [0] = "lock", "logout", "suspend", "hibernate", "reboot", "poweroff" }
local NAMES = { [0] = "Lock", "Log out", "Suspend", "Hibernate", "Restart", "Power off", "Settings" }
local SETTINGS = 6
-- The tiles from left to right, as the keys go along them: the
-- arrangement's (`text arrange.session_rows`), else VictiDE's own.
local DEFAULT_ORDER = { SETTINGS, 0, 1, 2, 3, 4, 5 }
local BY_NAME = { settings = SETTINGS, lock = 0, logout = 1, suspend = 2, hibernate = 3, restart = 4, poweroff = 5 }
local ORDER = DEFAULT_ORDER
on("text:arrange.session_rows", function(raw)
    local ok, names = pcall(json.decode, raw or "")
    if not ok or type(names) ~= "table" then
        ORDER = DEFAULT_ORDER
        return
    end
    local order = {}
    for _, n in ipairs(names) do
        if BY_NAME[n] ~= nil then
            order[#order + 1] = BY_NAME[n]
        end
    end
    ORDER = order
end)

local function shown(k)
    for _, o in ipairs(ORDER) do
        if o == k then
            return true
        end
    end
    return false
end
local COUNTDOWN = 10 -- seconds before a destructive action goes ahead

local seq = 0
local function request(...)
    seq += 1
    local words = { tostring(seq) }
    for _, w in ipairs({ ... }) do
        words[#words + 1] = tostring(w)
    end
    text["session.req"] = table.concat(words, " ")
end

local function enabled(k)
    if k == 0 or k == SETTINGS then
        return true
    elseif k == 1 then
        return fact["can.logout"]
    elseif k == 2 then
        return fact["can.suspend"]
    elseif k == 3 then
        return fact["can.hibernate"]
    elseif k == 4 then
        return fact["can.reboot"]
    end
    return fact["can.poweroff"]
end

-- Log out, restart and power off ask with a countdown; the rest act at once.
local function destructive(k)
    return k == 1 or k == 4 or k == 5
end

-- Suspend and hibernate, restart and power off may be blocked by an inhibitor.
local function inhibitable(k)
    return k >= 2 and k <= 5
end

local ticker = nil
local forced = false

local function stop_ticking()
    if ticker then
        cancel(ticker)
        ticker = nil
    end
end

local function to_menu()
    stop_ticking()
    forced = false
    fact.stage = "menu"
end

local function close()
    stop_ticking()
    fact.shown = false
    fact.stage = "menu"
end

-- Opens on `where` (a bar's output), else on the output the person is on
-- (the pointer's, as the supervisor says it); while shown, it stays where it is.
local function open_menu(where)
    if not fact.shown then
        text["session.where"] = (where ~= nil and where ~= "") and where or text["out.current"]
    end
    to_menu()
    -- The first tile that can be used, Lock where it is shown.
    fact.sel = if shown(0) then 0 else (ORDER[1] or 0)
    fact.kb_used = false
    fact.shown = true
    request("refresh")
end

local function act(k)
    fact.chosen = k
    fact.stage = "busy"
    text["card.title"] = NAMES[k]
    text["card.body"] = "Asking the system…"
    if forced then
        request("do", WORDS[k], "force")
    else
        request("do", WORDS[k])
    end
end

local function ask_with_countdown(k)
    fact.chosen = k
    fact.total = COUNTDOWN
    fact.left = COUNTDOWN
    fact.card_btn = 1
    fact.stage = "confirm"
    text["card.title"] = NAMES[k]
    text["card.main"] = NAMES[k] .. " now"
    text["card.quiet"] = "Cancel"
    local function say_left()
        local n = fact.left
        if k == 1 then
            text["card.body"] = "Your session ends in " .. n .. " s. Programs that are open are closed."
        elseif k == 4 then
            text["card.body"] = "The computer restarts in " .. n .. " s."
        else
            text["card.body"] = "The computer turns off in " .. n .. " s."
        end
    end
    say_left()
    stop_ticking()
    ticker = every(1000, function()
        if fact.stage ~= "confirm" then
            stop_ticking()
            return
        end
        fact.left = fact.left - 1
        say_left()
        if fact.left <= 0 then
            stop_ticking()
            act(k)
        end
    end)
end

-- What follows once nobody (or a "go ahead anyway") stands in the way.
local function go(k)
    if destructive(k) then
        ask_with_countdown(k)
    else
        act(k)
    end
end

local function pick(k)
    if not enabled(k) then
        return
    end
    fact.sel = k
    forced = false
    if k == SETTINGS then
        -- The supervisor starts it and says `done` (the menu closes) or
        -- `failed` (the card says why).
        fact.chosen = k
        request("settings")
    elseif inhibitable(k) then
        fact.chosen = k
        fact.stage = "checking"
        text["card.title"] = NAMES[k]
        text["card.body"] = "Asking the system…"
        request("check", WORDS[k])
    else
        go(k)
    end
end

on("checked", function(k)
    if fact.stage ~= "checking" or k ~= fact.chosen then
        -- Blocked after all, when acting: ask now.
        if fact.stage ~= "busy" or k ~= fact.chosen then
            return
        end
    end
    local list = json.decode(text["session.blockers"]) or {}
    if #list > 0 then
        model.blockers = list
        fact.card_btn = 0
        fact.stage = "blocked"
        local held = (k == 2 or k == 3) and "going to sleep" or (k == 4 and "the restart" or "turning off")
        text["card.title"] = (#list == 1 and "A program is holding back " or "Programs are holding back ") .. held
        text["card.main"] = NAMES[k] .. " anyway"
        text["card.quiet"] = "Cancel"
    else
        go(k)
    end
end)

on("confirm_now", function()
    local k = fact.chosen
    if fact.stage == "blocked" then
        forced = true
        if destructive(k) then
            ask_with_countdown(k)
        else
            act(k)
        end
    elseif fact.stage == "confirm" then
        stop_ticking()
        act(k)
    end
end)

on("back", function()
    local s = fact.stage
    if s == "menu" then
        close()
    elseif s ~= "busy" then
        to_menu()
    end
end)

on("done", function()
    close()
end)

on("failed", function()
    stop_ticking()
    fact.stage = "failed"
    text["card.title"] = "That did not work"
    text["card.body"] = text["session.error"]
    text["card.quiet"] = "Close"
end)

-- Left and Right: to the next tile that can be used (in the menu), or the
-- other button (on a card).
on("move", function(d)
    fact.kb_used = true
    if fact.stage == "menu" then
        if #ORDER == 0 then
            return
        end
        local at = 1
        for i, k in ipairs(ORDER) do
            if k == fact.sel then
                at = i
            end
        end
        for _ = 1, #ORDER do
            at = (at - 1 + d) % #ORDER + 1
            if enabled(ORDER[at]) then
                fact.sel = ORDER[at]
                return
            end
        end
    elseif fact.stage == "confirm" or fact.stage == "blocked" then
        fact.card_btn = 1 - fact.card_btn
    end
end)

on("pick", pick)
on("toggle", function()
    if fact.shown then
        close()
    else
        open_menu()
    end
end)
-- A bar's power button: on that bar's output.
on("toggle_here", function()
    if fact.shown then
        close()
    else
        open_menu(text["out.here"])
    end
end)
on("open", function()
    open_menu()
end)
on("close", close)

-- `victi-shell msg session reboot`: open on that action and ask.
on("ask", function(k)
    if not fact.shown then
        open_menu()
    end
    fact.sel = k
    -- The supervisor says what logind allows before it says `ask`.
    pick(k)
end)

-- What logind said, when it changes.
on("text:session.problem", function(p)
    fact.has_problem = p ~= nil and p ~= ""
end)
