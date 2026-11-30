-- The dock's logic: which items it shows, what a press, a middle press and
-- the menu do. It only reports; the scene draws and places everything.
--
-- Items, left to right: the launcher's button (`dock.launcher`), the
-- programs kept in it (`dock.pinned`, desktop ids, in that order), a
-- hairline, the programs running on this monitor that are not kept (as the
-- supervisor lists them, in the order they first appeared). A running
-- program is the windows of one app id (`dock.wm`); it is matched to a
-- desktop entry of scaena's `apps` by the entry's id, its StartupWMClass,
-- the id's last part (`org.mozilla.firefox` for `firefox`), each without
-- regard to case. One without an entry still gets an item: a generic icon
-- and its app id as its name.
--
-- What the dock asks of the rest of the shell goes into the live text
-- `dock.req` as one line, "SEQ WORDS…", which the supervisor follows and
-- carries out (`Shell::dock_request` in supervisor/src/shell.rs):
--
--   activate APP        focus its window used last on this monitor (showing
--                       its workspace), or, focused already, the next in
--                       the order they were used (a run of presses goes
--                       round them all)
--   launch              this output takes the focus, so what starts next opens here
--   launcher            the launcher, on this output
--   pin ID [PLACE] · unpin ID · move ID PLACE
--                       [dock] pinned of shell.toml (PLACE from 0)
--   menu APP ID|-       the window list and Open at Login for the menu
--                       (`text dock.menu_wins`, `fact dock.auto`, `emit menu_ready`)
--   window WINDOW       focus that window
--   show APPS NAME      metator's overview of its windows on this monitor
--                       (APPS: its app ids, split by commas; NAME: its name)
--   minimize APP        its windows here minimized
--   quit APP ID|-       close its windows everywhere, then end it if it stays
--   autostart ID on|off               ~/.config/autostart
--   icons NAME…         which of these icons are missing (`text dock.noicons`)
--
-- Programs are started the way the launcher starts them: scaena's
-- `apps.launch`, with an activation token, after the supervisor gave this
-- output the focus (so the new window opens on this monitor's workspace).

-- The supervisor sees the text as it is at the end of a frame, so two
-- requests written in one frame would be one: they go out one at a time,
-- 50 ms apart.
local seq = 0
local queue, pumping = {}, false

local function pump()
    if #queue == 0 then
        pumping = false
        return
    end
    pumping = true
    seq += 1
    text["dock.req"] = tostring(seq) .. " " .. table.remove(queue, 1)
    after(50, pump)
end

local function request(...)
    local words = {}
    for _, w in ipairs({ ... }) do
        words[#words + 1] = tostring(w)
    end
    queue[#queue + 1] = table.concat(words, " ")
    if not pumping then
        pump()
    end
end

local function lower(s)
    return string.lower(s or "")
end

-- ── the applications ─────────────────────────────────────────────
local by_id, by_class, by_last = {}, {}, {}

local function last_part(id)
    return string.match(id, "([^%.]+)$") or id
end

local function index_apps(list)
    by_id, by_class, by_last = {}, {}, {}
    for _, a in ipairs(list or {}) do
        local id = lower(a.id)
        if id ~= "" then
            by_id[id] = by_id[id] or a
            local l = last_part(id)
            by_last[l] = by_last[l] or a
        end
        local c = lower(a.wmclass)
        if c ~= "" then
            by_class[c] = by_class[c] or a
        end
    end
end

-- The desktop entry of a running program's app id, or nil.
local function entry_of(app_id)
    local l = lower(app_id)
    if l == "" then
        return nil
    end
    return by_id[l] or by_class[l] or by_last[l] or by_last[last_part(l)]
end

-- The entry of a pinned desktop id, or nil (not installed).
local function entry_by_id(id)
    return by_id[lower(id)]
end

local function display_name(a)
    if a == nil then
        return nil
    end
    if a.local_name ~= nil and a.local_name ~= "" then
        return a.local_name
    end
    return a.name
end

-- Icons an entry names that are not there (the supervisor looks: `icons
-- NAME…` answered with `text dock.noicons`): those get the generic icon.
local asked, missing = {}, {}

local function has_icon(e)
    local icon = e and e.icon or ""
    return icon ~= "" and not missing[icon]
end

-- Asked until answered: the supervisor may not follow the scene yet when
-- it starts (a request written before that is not seen).
local unanswered = {}
local waiting = false

local function send_icons()
    if #unanswered == 0 then
        waiting = false
        return
    end
    waiting = true
    request("icons", table.unpack(unanswered))
    after(2000, send_icons)
end

local function ask_icons(names)
    for _, n in ipairs(names) do
        if n ~= "" and not asked[n] and not string.find(n, "%s") then
            asked[n] = true
            unanswered[#unanswered + 1] = n
        end
    end
    if #unanswered > 0 and not waiting then
        send_icons()
    end
end

-- ── the items ────────────────────────────────────────────────────
local pinned = {}
local programs = {}
local mode = "tiling"
local items = {} -- what each model record stands for

-- Each program's own number (the model's `key`): the scene finds a carried
-- item by it, whatever index the order puts it at. A kept program and the
-- same program running and then kept are one: both by its desktop id.
local keys, next_key = {}, 0
local function key_of(name)
    if keys[name] == nil then
        keys[name] = next_key
        next_key += 1
    end
    return keys[name]
end

-- A new order on its way: who moved, and to which place among the kept
-- (from 1), for assistive technology and for the keyboard's ring to follow.
local moved_key, moved_place, ring_follows = nil, 0, false
local said_seq = 0

local function parse(raw, default)
    if raw == nil or raw == "" then
        return default
    end
    local ok, v = pcall(json.decode, raw)
    if ok and type(v) == "table" then
        return v
    end
    log("not JSON:", raw)
    return default
end

local function say_of(name, running, n, is_pinned, focused)
    local parts = { name }
    if running then
        parts[#parts + 1] = n == 1 and "running, 1 window" or ("running, " .. n .. " windows")
    end
    if is_pinned then
        parts[#parts + 1] = "pinned"
    end
    if focused then
        parts[#parts + 1] = "focused"
    end
    return table.concat(parts, ", ")
end

local function rebuild()
    local rows = {}
    items = {}
    local function add(meta, row)
        items[#items + 1] = meta
        rows[#rows + 1] = row
    end
    if fact["dock.launcher"] then
        add({ kind = 1 }, { kind = 1, name = "Applications", say = "Applications", icon = "", has_icon = false, n = 0 })
    end
    -- Which running program each pinned id is.
    local taken = {}
    local running_of = {}
    for _, p in ipairs(programs) do
        local e = entry_of(p.app_id)
        local key = e and lower(e.id) or nil
        for _, id in ipairs(pinned) do
            if not taken[p.app_id] and (lower(id) == key or lower(id) == lower(p.app_id)) and running_of[lower(id)] == nil then
                running_of[lower(id)] = p
                taken[p.app_id] = true
            end
        end
    end
    for _, id in ipairs(pinned) do
        local e = entry_by_id(id)
        local p = running_of[lower(id)]
        local name = display_name(e) or id
        local n = p and p.n or 0
        local key = key_of(lower(e and e.id or id))
        add(
            { kind = 0, desktop = e and e.id or id, pin_id = id, entry = e, app_id = p and p.app_id, app_ids = p and { p.app_id } or {}, n = n, pinned = true, name = name, key = key },
            {
                kind = 0,
                name = name,
                say = say_of(name, p ~= nil, n, true, p and p.focused),
                icon = e and e.icon or "",
                has_icon = has_icon(e),
                n = n,
                focused = p ~= nil and p.focused == true,
                pinned = true,
                key = key,
                movable = true,
            }
        )
    end
    local others = {}
    for _, p in ipairs(programs) do
        if not taken[p.app_id] then
            others[#others + 1] = p
        end
    end
    if #others > 0 and #pinned > 0 then
        add({ kind = 2 }, { kind = 2, name = "", say = "", icon = "", has_icon = false, n = 0 })
    end
    for _, p in ipairs(others) do
        local e = entry_of(p.app_id)
        local name = display_name(e) or (p.app_id ~= "" and p.app_id or "Window")
        local key = key_of(e and lower(e.id) or ("app:" .. p.app_id))
        add(
            { kind = 0, desktop = e and e.id or nil, entry = e, app_id = p.app_id, app_ids = { p.app_id }, n = p.n, pinned = false, name = name, key = key },
            {
                kind = 0,
                name = name,
                say = say_of(name, true, p.n, false, p.focused),
                icon = e and e.icon or "",
                has_icon = has_icon(e),
                n = p.n,
                focused = p.focused == true,
                pinned = false,
                key = key,
                movable = e ~= nil,
            }
        )
    end
    model.items = rows
    -- The program moved last has landed: say where, and move the ring with it.
    if moved_key ~= nil then
        local kept, at = 0, nil
        for i, m in ipairs(items) do
            if m.kind == 0 and m.pinned then
                kept += 1
                if m.key == moved_key and kept == moved_place then
                    at = { i = i, place = kept, name = m.name }
                end
            end
        end
        if at ~= nil then
            moved_key = nil
            if ring_follows then
                fact.kb_pos = at.i - 1
                ring_follows = false
            end
            said_seq += 1
            local mine = said_seq
            text["dock.said"] = at.name .. " moved to place " .. at.place .. " of " .. kept
            fact.said_on = true
            after(8000, function()
                if mine == said_seq then
                    fact.said_on = false
                    text["dock.said"] = ""
                end
            end)
        end
    end
    local names = {}
    for _, m in ipairs(items) do
        if m.entry then
            names[#names + 1] = m.entry.icon or ""
        end
    end
    ask_icons(names)
    -- The menu's owner went away: so does its menu.
    if fact.menu_open and items[(fact.menu_for or -1) + 1] == nil then
        fact.menu_open = false
    end
end

-- While a dropped item glides to its place the new order waits: it lands
-- first, then the order catches up with where it already is.
local holding, held = false, nil

local function take_pinned(raw)
    if holding then
        held = raw
        return
    end
    pinned = parse(raw, {})
    rebuild()
end

local function take_wm(raw)
    local v = parse(raw, nil)
    if v == nil then
        programs = {}
    else
        programs = v.programs or {}
        mode = v.mode or "tiling"
    end
    rebuild()
end

if not sys.watch("apps", function(list)
    index_apps(list)
    rebuild()
end) then
    log("this system has no application list")
end

on("icons_checked", function()
    missing = {}
    for _, n in ipairs(parse(text["dock.noicons"], {})) do
        missing[n] = true
    end
    unanswered = {}
    rebuild()
end)

on("text:dock.pinned", take_pinned)
on("text:dock.wm", take_wm)
on("fact:dock.launcher", function()
    rebuild()
end)
on("fact:wm.present", function(present)
    if not present then
        programs = {}
        rebuild()
    end
end)
take_pinned(text["dock.pinned"])
take_wm(text["dock.wm"])

-- ── starting programs ────────────────────────────────────────────
local function exec_of(e, new_window)
    if e == nil then
        return nil
    end
    if new_window then
        for _, a in ipairs(e.actions or {}) do
            local id = lower(a.id)
            if id == "new-window" or id == "new_window" or id == "newwindow" then
                return a.exec
            end
        end
    end
    return e.exec
end

local function start(meta, new_window)
    local exec = exec_of(meta.entry, new_window)
    if exec == nil or exec == "" then
        log("nothing to start for", meta.name)
        return
    end
    -- This output first, so the window opens here.
    request("launch")
    after(60, function()
        local ok, err = pcall(sys.call, "apps.launch", exec)
        if not ok then
            log("cannot start", meta.name, err)
        end
    end)
end

on("item_press", function(i)
    local meta = items[i + 1]
    if meta == nil or meta.kind == 2 then
        return
    end
    if meta.kind == 1 then
        request("launcher")
    elseif meta.app_id ~= nil then
        request("activate", meta.app_id)
    else
        start(meta, false)
    end
end)

on("item_middle", function(i)
    local meta = items[i + 1]
    if meta ~= nil and meta.kind == 0 then
        start(meta, true)
    end
end)

-- ── the menu ─────────────────────────────────────────────────────
-- Actions of the rows (the scene's `act`).
local WINDOW, OPTIONS, SHOW, MINIMIZE, QUIT, OPEN = 1, 2, 3, 4, 5, 6
local KEEP, REMOVE, LOGIN = 10, 11, 12

local owner = nil -- the item whose menu it is
local wins = {}
local wins_ready = false
local rows, subs = {}, {}

local function first_enabled(list, from, step)
    local i = from
    for _ = 1, #list do
        i += step
        if i < 0 then
            i = #list - 1
        elseif i >= #list then
            i = 0
        end
        local r = list[i + 1]
        if r and not r.separator and r.enabled ~= false then
            return i
        end
    end
    return -1
end

local function build_subs()
    subs = {}
    local auto = fact["dock.auto"] or -1
    if owner.pinned then
        subs[#subs + 1] = { label = "Remove from Dock", act = REMOVE }
    else
        -- Not a check item: kept, the row says Remove from Dock instead.
        subs[#subs + 1] = { label = "Keep in Dock", act = KEEP, enabled = owner.desktop ~= nil }
    end
    subs[#subs + 1] = { label = "Open at Login", act = LOGIN, checked = auto > 0 and 1 or 0, enabled = auto >= 0 and owner.desktop ~= nil }
    model.sub_rows = subs
end

local function build_menu()
    rows = {}
    local running = owner.app_id ~= nil
    if running then
        if wins_ready then
            for k, w in ipairs(wins) do
                rows[#rows + 1] = { label = w.title ~= "" and w.title or owner.name, act = WINDOW, arg = k }
            end
        else
            -- Until the supervisor says the windows, a row for each with the
            -- program's name: the menu opens at its size, so its popup is not
            -- made again when the titles come (a popup made again after the
            -- press has no grab: no keys, no Escape).
            for _ = 1, owner.n or 0 do
                rows[#rows + 1] = { label = owner.name, act = WINDOW, arg = 0 }
            end
        end
        if #rows > 0 then
            rows[#rows + 1] = { separator = true, label = "" }
        end
    else
        rows[#rows + 1] = { label = "Open", act = OPEN }
        rows[#rows + 1] = { separator = true, label = "" }
    end
    rows[#rows + 1] = { label = "Options", act = OPTIONS, children = 1 }
    local opt = #rows - 1
    if running then
        local all = {}
        -- The overview of its windows here: with one, the window's own row
        -- above does what it would (metator would only focus it).
        if (owner.n or 0) >= 2 then
            all[#all + 1] = { label = "Show All Windows", act = SHOW }
        end
        if mode == "stacking" then
            all[#all + 1] = { label = "Minimize All Windows", act = MINIMIZE }
        end
        if #all > 0 then
            rows[#rows + 1] = { separator = true, label = "" }
            for _, r in ipairs(all) do
                rows[#rows + 1] = r
            end
        end
        rows[#rows + 1] = { separator = true, label = "" }
        rows[#rows + 1] = { label = "Quit", act = QUIT }
    end
    model.menu_rows = rows
    fact.opt_idx = opt
    text.menu_name = owner.name
    build_subs()
    -- The keyboard starts on the first row that can be chosen.
    fact.menu_sel = first_enabled(rows, -1, 1)
    fact.sub_sel = -1
end

on("item_menu", function(i)
    local meta = items[i + 1]
    if meta == nil or meta.kind ~= 0 then
        return
    end
    if fact.menu_open and owner == meta then
        fact.menu_open = false
        return
    end
    owner = meta
    wins = {}
    wins_ready = false
    fact["dock.auto"] = -1
    fact.menu_for = i
    build_menu()
    fact.menu_open = true
    -- The window list and Open at Login come from the supervisor.
    request("menu", meta.app_id or "-", meta.desktop or "-")
end)

on("menu_ready", function()
    if owner == nil then
        return
    end
    wins = parse(text["dock.menu_wins"], {})
    wins_ready = true
    build_menu()
end)

on("fact:dock.auto", function()
    if owner ~= nil then
        build_subs()
    end
end)

local function close_menu()
    fact.menu_open = false
    owner = nil
end

-- `keyboard`: chosen with Enter or Right (Options then moves the keyboard
-- into the submenu); else pressed.
local function do_row(r, keyboard)
    if r == nil or r.separator or r.enabled == false or owner == nil then
        return
    end
    local act = r.act
    if act == OPTIONS then
        fact.menu_hot = fact.opt_idx
        if keyboard then
            fact.sub_kb = true
            fact.sub_sel = first_enabled(subs, -1, 1)
        end
        return
    end
    if act == WINDOW then
        local w = wins[r.arg]
        if w == nil then
            -- Its window not said yet (the rows are there before the titles).
            return
        end
        request("window", w.id)
    elseif act == OPEN then
        start(owner, false)
    elseif act == SHOW then
        request("show", table.concat(owner.app_ids, ","), owner.name)
    elseif act == MINIMIZE then
        request("minimize", owner.app_id)
    elseif act == QUIT then
        request("quit", owner.app_id, owner.desktop or "-")
    elseif act == KEEP then
        request("pin", owner.desktop)
    elseif act == REMOVE then
        request("unpin", owner.desktop)
    elseif act == LOGIN then
        local on_now = (fact["dock.auto"] or -1) > 0
        request("autostart", owner.desktop, on_now and "off" or "on")
        -- The menu stays: the check mark follows what the supervisor says.
        return
    end
    close_menu()
end

on("menu_choose", function(i)
    do_row(rows[i + 1], false)
end)

on("sub_choose", function(i)
    do_row(subs[i + 1], false)
end)

on("menu_key", function(k)
    if not fact.menu_open then
        return
    end
    if fact.sub_kb then
        if k == 1 then
            fact.sub_sel = first_enabled(subs, fact.sub_sel, 1)
        elseif k == 2 then
            fact.sub_sel = first_enabled(subs, fact.sub_sel, -1)
        elseif k == 4 then
            fact.sub_kb = false
            fact.menu_hot = -1
        elseif k == 5 then
            do_row(subs[fact.sub_sel + 1], true)
        end
        return
    end
    if k == 1 then
        fact.menu_sel = first_enabled(rows, fact.menu_sel, 1)
    elseif k == 2 then
        fact.menu_sel = first_enabled(rows, fact.menu_sel, -1)
    elseif k == 3 or k == 5 then
        local r = rows[fact.menu_sel + 1]
        if r and (r.act == OPTIONS or k == 5) then
            do_row(r, true)
        end
    end
end)

on("fact:menu_open", function(open)
    if not open then
        owner = nil
    end
end)

-- ── moving programs in the dock ──────────────────────────────────
-- How long a dropped item takes to land (the scene's `gl` spring, 200 ms).
local LAND = 240

-- Where the kept programs start: after the launcher's button.
local function kept_lo()
    return (items[1] and items[1].kind == 1) and 1 or 0
end

local function kept_count()
    local k = 0
    for _, m in ipairs(items) do
        if m.kind == 0 and m.pinned then
            k += 1
        end
    end
    return k
end

-- Asks for a program to be put at a place among the kept ones (from 0):
-- moved if it is kept, kept there if not. False if there is nothing to ask.
local function put_at(meta, place)
    if meta.pinned then
        request("move", meta.pin_id, place)
    elseif meta.desktop ~= nil then
        request("pin", meta.desktop, place)
    else
        return false
    end
    moved_key, moved_place = meta.key, place + 1
    return true
end

local drop_seq = 0

on("item_drop", function(code)
    local from, to = code // 100, code % 100
    local meta = items[from + 1]
    drop_seq += 1
    local mine = drop_seq
    local function landed()
        if mine == drop_seq then
            fact.landing = false
        end
    end
    if meta == nil or meta.kind ~= 0 or to == from or not put_at(meta, to - kept_lo()) then
        -- Back to its place: nothing to wait for but the glide.
        after(LAND, landed)
        return
    end
    holding = true
    after(LAND, function()
        holding = false
        if held ~= nil then
            local raw = held
            held = nil
            take_pinned(raw)
        end
    end)
    -- The supervisor answers at once; if no new order comes, it goes back.
    after(3000, function()
        if mine == drop_seq and fact.landing then
            moved_key = nil
            emit("land_back")
            after(LAND, landed)
        end
    end)
end)

-- Ctrl+Left and Ctrl+Right on the item with the ring: a kept one swaps with
-- its neighbour; the first running one after the hairline is kept, last.
on("item_nudge", function(code)
    local i, right = code // 2, code % 2 == 1
    local meta = items[i + 1]
    if meta == nil or meta.kind ~= 0 then
        return
    end
    local lo, kept = kept_lo(), kept_count()
    local place
    if meta.pinned then
        place = (i - lo) + (right and 1 or -1)
        if place < 0 or place >= kept then
            return
        end
    elseif not right and items[i] ~= nil and items[i].kind == 2 then
        place = kept
    else
        return
    end
    if put_at(meta, place) then
        ring_follows = true
    end
end)
