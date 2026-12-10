-- The notifications' logic: which notifications pop up and for how long,
-- and what the centre holds. The server itself is scaena's (`notifications`
-- service); it is told to keep every notification (`notifications.keep`),
-- so that the ones that time out here stay in the centre and can still be
-- acted on, and the timeouts are kept here: per popup, paused while the
-- pointer is over the stack, with the length shell.toml says.

local TICK = 250 -- ms between two looks at the timers
local since_said = 0 -- ms since the popups' time left was last said
local LEAVE = 240 -- ms a card takes to leave

local known = {} -- id → { seen = bool, popped = bool, remaining = ms, sticky = bool }
local list = {} -- the server's list, newest first
local queue = {} -- ids that wait to pop up, oldest first
local shown = {} -- ids popped up now, newest first
local leaving = {} -- id → true while a card leaves
local hovered = false
local resume = nil
-- The timers run only while a popup counts down: idle, the logic sleeps (a
-- tick every 250 ms for nothing kept the shell awake, found in a soak run). Not
-- while the pointer holds the stack, and not for cards that stay until
-- dismissed (critical ones, or a timeout of 0): a critical card left on the
-- screen ticked four times a second for as long as it stayed (found in a soak run).
local tick -- the timers' step, below
local ticking = nil -- its `every` while a popup counts down
local aging = nil -- the cards' "now" → "1 min", while a card shows (below)


local function by_id(id)
    for _, n in ipairs(list) do
        if n.id == id then
            return n
        end
    end
    return nil
end

-- How long ago, in a few words.
local function ago(t)
    local s = os.time() - (t or os.time())
    if s < 60 then
        return "now"
    elseif s < 3600 then
        return tostring(s // 60) .. " min"
    elseif s < 86400 then
        return tostring(s // 3600) .. " h"
    end
    return os.date("%d %b", t)
end

-- A record for a card.
-- The share of its time a popup has left (1 while it is not counting).
local function life_of(id)
    local k = known[id]
    local timeout = fact.timeout_ms or 5000
    if k == nil or k.sticky or timeout <= 0 or not k.popped then
        return 1
    end
    return math.clamp(k.remaining / timeout, 0, 1)
end

local function card(n, extra)
    local actions = {}
    for _, a in ipairs(n.actions or {}) do
        if a.key ~= "default" and #actions < 3 then
            actions[#actions + 1] = { key = a.key, label = a.label }
        end
    end
    local r = {
        id = n.id,
        app = (n.app ~= nil and n.app ~= "") and n.app or "Notification",
        title = (n.title ~= nil and n.title ~= "") and n.title or n.app or "",
        body = n.body or "",
        icon = n.icon or "",
        image = n.image or "",
        has_icon = (n.icon or "") ~= "",
        -- A picture that is only the application's icon again is not shown twice.
        has_image = (n.image or "") ~= "" and n.image ~= n.icon,
        has_body = (n.body or "") ~= "",
        urgency = n.urgency or 1,
        ago = ago(n.time),
        fresh = extra and extra.fresh or false,
        leaving = leaving[n.id] == true,
        -- (The centre's list keeps 1: it does not change as time goes.)
        life = if extra and extra.popup then life_of(n.id) else 1,
        sticky = known[n.id] ~= nil and known[n.id].sticky == true,
        actions = actions,
        default = false,
    }
    for _, a in ipairs(n.actions or {}) do
        if a.key == "default" then
            r.default = true
        end
    end
    return r
end

local fresh_id = nil

-- Whether a card shown counts down now.
local function counting()
    if hovered then
        return false
    end
    for _, id in ipairs(shown) do
        local k = known[id]
        if k and not k.sticky and not leaving[id] then
            return true
        end
    end
    return false
end

-- Starts or stops the timers' step as `counting` says.
local function retick()
    local want = counting()
    if want and not ticking then
        ticking = every(TICK, tick)
    elseif not want and ticking then
        cancel(ticking)
        ticking = nil
    end
end

local function bottom()
    return fact.corner == "bottom_left" or fact.corner == "bottom_right"
end

-- Hands the lists to the scene and tells the bars what waits.
-- The popups' model alone.
local function publish_pops()
    local pops = {}
    for _, id in ipairs(shown) do
        local n = by_id(id)
        if n then
            pops[#pops + 1] = card(n, { fresh = (id == fresh_id), popup = true })
        end
    end
    -- Newest nearest the corner: at the top for a top corner, at the bottom for a bottom one.
    if bottom() then
        local r = {}
        for i = #pops, 1, -1 do
            r[#r + 1] = pops[i]
        end
        pops = r
    end
    model.pops = pops
    return pops
end

function publish()
    local pops = publish_pops()
    local all = {}
    local waiting = 0
    for _, n in ipairs(list) do
        if #all < 40 then
            all[#all + 1] = card(n)
        end
        local k = known[n.id]
        if k and not k.seen and not k.popped then
            waiting += 1
        end
    end
    model.all = all
    fact["notif.count"] = waiting
    -- The latest few, for a bar of its own (`text notif.list`).
    local brief = {}
    for _, n in ipairs(all) do
        if #brief >= 8 then
            break
        end
        brief[#brief + 1] = { id = n.id, app = n.app, title = n.title, body = string.sub(n.body, 1, 240), icon = n.icon, ago = n.ago }
    end
    -- (An empty table is said as an empty list: the encoder cannot tell.)
    local ok, said = true, "[]"
    if #brief > 0 then
        ok, said = pcall(json.encode, brief)
    end
    if ok and text["notif.list"] ~= said then
        text["notif.list"] = said
    end
    retick()
    -- "now" becomes "1 min": the times are kept true while a card shows
    -- them (a popup, or the centre open); with none shown, no timer wakes
    -- the logic, and the centre's times are made anew as it opens.
    local seen = #shown > 0 or fact.centre_open == true
    if seen and not aging then
        aging = every(30000, publish)
    elseif not seen and aging then
        cancel(aging)
        aging = nil
    end
    -- The popups' surface goes to the primary monitor when there are any;
    -- with none it is closed (and unmapped) where it was.
    local want = text["out.primary"] or ""
    if #pops > 0 and want ~= "" and text["notif.where"] ~= want then
        text["notif.where"] = want
    end
    local any = false
    for _ in pairs(leaving) do
        any = true
    end
    fact.leaving_any = any
end

local function is_shown(id)
    for i, s in ipairs(shown) do
        if s == id then
            return i
        end
    end
    return nil
end

-- Fills the stack from the queue, up to max_visible.
local function fill()
    local max = math.max(1, math.floor(fact.max_visible or 5))
    while #shown < max and #queue > 0 do
        local id = table.remove(queue, 1)
        if by_id(id) then
            table.insert(shown, 1, id)
            fresh_id = id
            local k = known[id]
            k.popped = true
            local timeout = fact.timeout_ms or 5000
            k.sticky = timeout <= 0 or (by_id(id).urgency or 1) >= 2
            k.remaining = timeout
            after(450, function()
                if fresh_id == id then
                    fresh_id = nil
                    publish()
                end
            end)
        end
    end
end

-- A popup goes down: it slides out, then it is gone from the stack.
local function pop_down(id, seen)
    local k = known[id]
    if k then
        k.popped = false
        if seen then
            k.seen = true
        end
    end
    if not is_shown(id) or leaving[id] then
        return
    end
    leaving[id] = true
    publish()
    after(LEAVE, function()
        leaving[id] = nil
        local i = is_shown(id)
        if i then
            table.remove(shown, i)
        end
        fill()
        publish()
    end)
end

-- The server's list changed.
function refresh()
    local present = {}
    for _, n in ipairs(list) do
        present[n.id] = true
        if not known[n.id] then
            known[n.id] = { seen = false, popped = false, remaining = 0 }
            -- Do not disturb lets only critical ones through; the rest go
            -- straight to the centre.
            if (not fact["notif.dnd"] or (n.urgency or 1) >= 2) and not fact.centre_open then
                queue[#queue + 1] = n.id
            elseif fact.centre_open then
                known[n.id].seen = true
            end
        elseif is_shown(n.id) and not leaving[n.id] then
            -- Replaced (same id, new content): its time starts again.
            local k = known[n.id]
            k.remaining = fact.timeout_ms or 5000
        end
    end
    -- Gone from the server (dismissed, acted on, closed by its application).
    for id in pairs(known) do
        if not present[id] then
            known[id] = nil
            local i = is_shown(id)
            if i and not leaving[id] then
                leaving[id] = true
                after(LEAVE, function()
                    leaving[id] = nil
                    local j = is_shown(id)
                    if j then
                        table.remove(shown, j)
                    end
                    fill()
                    publish()
                end)
            end
            for q = #queue, 1, -1 do
                if queue[q] == id then
                    table.remove(queue, q)
                end
            end
        end
    end
    fill()
    publish()
end

-- The timers, while a popup shows (`publish` starts and stops them).
tick = function()
    if hovered then
        return
    end
    local due = {}
    for _, id in ipairs(shown) do
        local k = known[id]
        if k and not k.sticky and not leaving[id] then
            k.remaining -= TICK
            if k.remaining <= 0 then
                due[#due + 1] = id
            end
        end
    end
    for _, id in ipairs(due) do
        pop_down(id, false)
    end
    -- The time left, said once a second (a look draws it as a line): the
    -- popups only, so the centre's list is left as it is.
    since_said += TICK
    if #due == 0 and since_said >= 1000 then
        since_said = 0
        publish_pops()
    end
    retick()
end

-- The primary monitor changed: popups shown follow it.
on("text:out.primary", publish)

on("pops_hover", function(v)
    if v == 1 then
        hovered = true
        if resume then
            cancel(resume)
            resume = nil
        end
        retick()
    else
        -- Moving from one card to the next leaves one and enters the other:
        -- wait a moment before the timers run again.
        if resume then
            cancel(resume)
        end
        resume = after(300, function()
            hovered = false
            resume = nil
            retick()
        end)
    end
end)

-- ── what the cards say ───────────────────────────────────────────

local function pop_record(i)
    return model.pops[i + 1]
end

local function activate(r)
    if not r then
        return
    end
    if r.default then
        pcall(sys.call, "notifications.invoke", r.id, "default")
    else
        pcall(sys.call, "notifications.dismiss", r.id)
    end
end

local function dismiss(r)
    if r then
        pcall(sys.call, "notifications.dismiss", r.id)
    end
end

local function act(r, k)
    if r and r.actions[k + 1] then
        pcall(sys.call, "notifications.invoke", r.id, r.actions[k + 1].key)
    end
end

on("pop_open", function(i) activate(pop_record(i)) end)
on("pop_close", function(i) dismiss(pop_record(i)) end)
on("pop_swipe", function(i)
    local r = pop_record(i)
    after(120, function() dismiss(r) end)
end)
on("pop_action", function(v) act(pop_record(v // 8), v % 8) end)
on("all_open", function(i) activate(model.all[i + 1]) end)
on("all_close", function(i) dismiss(model.all[i + 1]) end)
on("all_action", function(v) act(model.all[v // 8 + 1], v % 8) end)
on("all_hover", function() end)

-- ── do not disturb, the centre ───────────────────────────────────

local function set_dnd(on_)
    fact["notif.dnd"] = on_
    if on_ then
        -- What waits to pop up goes to the centre instead, critical ones excepted.
        for q = #queue, 1, -1 do
            local n = by_id(queue[q])
            if n and (n.urgency or 1) < 2 then
                table.remove(queue, q)
            end
        end
    end
    publish()
end

on("dnd_toggle", function() set_dnd(not fact["notif.dnd"]) end)
on("dnd_set", function(v) set_dnd(v == 1) end)

-- The centre opened or closed: by a rule (Escape) or by the logic, which
-- calls this itself (a fact the logic sets is not heard back).
function centre_changed(open)
    if open then
        -- Opening the centre is seeing what is in it; the popups give way.
        for _, n in ipairs(list) do
            if known[n.id] then
                known[n.id].seen = true
            end
        end
        for _, id in ipairs(shown) do
            pop_down(id, true)
        end
        queue = {}
        fact.centre_sel = 0
        fact.centre_kb = false
    end
    publish()
end
on("fact:centre_open", centre_changed)

local function centre_toggle()
    fact.centre_open = not fact.centre_open
    centre_changed(fact.centre_open)
end
on("centre_toggle", centre_toggle)
-- From a bar's bell: the scene opens it on that bar's output.
on("centre_toggle_here", centre_toggle)

on("clear_all", function()
    pcall(sys.call, "notifications.clear")
end)

-- The corner moved: the stack's order follows it.
on("fact:corner", function(c)
    fact.centre_side = (c == "top_left" or c == "bottom_left") and "left" or "right"
    publish()
end)
fact.centre_side = (fact.corner == "top_left" or fact.corner == "bottom_left") and "left" or "right"
publish()

-- Last, once everything above exists: the server reports at once.
if not sys.watch("notifications", function(l)
    list = l
    refresh()
end) then
    log("no session bus: no notifications")
end
pcall(sys.call, "notifications.keep", true)
