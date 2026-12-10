-- The desktop widgets' logic: this output's widgets from the layout the
-- supervisor says (`wid.layout`) into each type's model, the edit mode's
-- requests, and what a few widgets work out for themselves (the month's
-- grid, the moon's phase, the network's throughput and the histories of
-- the monitor, a note's text, the shortcuts' programs). It only reports;
-- the scene draws and places everything.
--
-- What it asks of the rest of the shell goes into the live text `wid.req`
-- as one line, "SEQ WORDS…", which the supervisor follows and carries out
-- (supervisor/src/shell/desk.rs, `widget_act`):
--
--   move ID X Y      let go there: it lands on the grid, lined up with its
--                    neighbours, kept on this output; saved in shell.toml
--   place ID X Y     moved there by the keyboard: on the grid only
--   size ID          its next size        remove ID        add TYPE
--   done · edit      the edit mode off, on
--   wm ACTION…       as this output's bar asks (a workspace, the layout)
--   dnd · night      do not disturb, the night light: on or off
--   launch           this output takes the focus (a shortcut starts next)
--   player           the full-screen player, where there is one
--   settings         Settings, on its Widgets page
--   plugin act KEY widget N   a press in a plugin's widget (lib/kit.scn's N)
--
-- Only the types this output has are in the scene (the supervisor's copy
-- leaves the others out), so a model or a service of a type that is not
-- there is never touched: `present[type]`.

local seq = 0
local queue, pumping = {}, false

-- The supervisor sees the text as it is at the end of a frame: two
-- requests in one frame would be one, so they go out 50 ms apart.
local function pump()
    if #queue == 0 then
        pumping = false
        return
    end
    pumping = true
    seq += 1
    text["wid.req"] = tostring(seq) .. " " .. table.remove(queue, 1)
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

local function parse(raw, default)
    if raw == nil or raw == "" then
        return default
    end
    local ok, v = pcall(json.decode, raw)
    if ok and v ~= nil then
        return v
    end
    return default
end

-- ── the layout ───────────────────────────────────────────────────
-- Each type's model in the scene.
local MODELS = {
    clock = "clocks", analog = "analogs", calendar = "calendars", moon = "moons",
    media = "medias", visualizer = "visualizers", volume = "volumes", battery = "batteries",
    network = "networks", devices = "devicess", notifications = "notifs", workspaces = "wss",
    keyboard = "keyboards", nightlight = "nights", note = "notes", shortcuts = "shortcutss",
    system = "systems", monitor = "monitors", netspeed = "netspeeds", disks = "diskws",
    processes = "procws", weather = "weathers", missing = "missings", plugin = "plugws",
}
-- The options each type's part reads, as o1 and o2.
local OPTIONS = {
    clock = { "seconds", "date" }, analog = { "seconds" }, calendar = { "monday" },
    visualizer = { "mirror" }, processes = { "count" },
}
local SIZES = { s = 0, m = 1, l = 2, xl = 3 }

local items = {}       -- this output's widgets, as the supervisor said them
local by_slot = {}     -- slot → item
local present = {}     -- type → true
local rows = {}        -- type → the rows of its model, as last set

local function number_of(v)
    if v == true then
        return 1
    elseif v == false or v == nil then
        return 0
    end
    return tonumber(v) or 0
end

local function set_model(kind, list)
    rows[kind] = list
    local name = MODELS[kind]
    if name ~= nil then
        local ok, err = pcall(function()
            model[name] = list
        end)
        if not ok then
            log("widgets: no model for", kind, err)
        end
    end
end

local after_layout = {}     -- what a type works out again when the layout changes

local function rebuild()
    local by_type = {}
    for _, it in ipairs(items) do
        local kind = it.type
        local list = by_type[kind] or {}
        if kind == "shortcuts" then
            -- Its own, with its programs (take_shortcuts).
            list = nil
        end
        local opts = OPTIONS[kind] or {}
        if list ~= nil then
            local row = {
                id = it.id, title = it.title or it.id, slot = it.slot, x = it.x, y = it.y, w = it.w, h = it.h,
                sz = SIZES[it.size] or 1, size = it.size or "m", sizes = #(it.sizes or { 1 }),
                o1 = number_of(it[opts[1] or ""]), o2 = number_of(it[opts[2] or ""]),
            }
            if kind == "missing" then
                row.kind = it.kind
            end
            list[#list + 1] = row
            by_type[kind] = list
        end
    end
    for kind, _ in pairs(MODELS) do
        if kind == "shortcuts" then
            continue
        end
        if by_type[kind] ~= nil or (rows[kind] ~= nil and #rows[kind] > 0) then
            set_model(kind, by_type[kind] or {})
        end
    end
    for _, f in ipairs(after_layout) do
        f()
    end
end

local watched = {}
local function watch_once(service, f)
    if watched[service] then
        return
    end
    watched[service] = true
    if not sys.watch(service, f) then
        log("widgets: this system has no", service)
    end
end

local starters = {}         -- type → what it starts the first time it is here

local function take_layout(raw)
    items = parse(raw, {})
    by_slot = {}
    present = {}
    for _, it in ipairs(items) do
        by_slot[it.slot] = it
        present[it.type] = true
    end
    for kind, start in pairs(starters) do
        if present[kind] then
            starters[kind] = nil
            start()
        end
    end
    rebuild()
end

-- ── the edit mode ────────────────────────────────────────────────
local function grid()
    return math.max(1, fact["wid.grid"] or 8)
end

local function snap(v)
    local g = grid()
    return math.floor(v / g + 0.5) * g
end

on("moved", function()
    local it = by_slot[fact["mv.slot"]]
    if it == nil then
        return
    end
    local x, y = snap(fact["mv.x"]), snap(fact["mv.y"])
    -- Where it was let go is its place until the supervisor says where it
    -- landed: the scene drops what it was carried by in the same frame.
    it.x, it.y = x, y
    rebuild()
    emit("landed")
    request("move", it.id, x, y)
end)

on("remove", function(slot)
    local it = by_slot[slot]
    if it ~= nil then
        request("remove", it.id)
        fact.sel = -1
    end
end)

on("resize", function(slot)
    local it = by_slot[slot]
    if it ~= nil then
        request("size", it.id)
    end
end)

on("edit_me", function()
    request("edit")
end)

on("done", function()
    request("done")
end)

local gallery = {}
on("text:wid.gallery", function(raw)
    gallery = parse(raw, {})
    local list = {}
    for _, g in ipairs(gallery) do
        list[#list + 1] = { name = g.name, title = g.title }
    end
    pcall(function()
        model.gal = list
    end)
end)

on("add", function(i)
    local g = gallery[i + 1]
    if g ~= nil then
        request("add", g.name)
    end
end)

-- Tab: the next widget, by its slot.
on("next_one", function()
    local now = fact.sel or -1
    local best, first = nil, nil
    for _, it in ipairs(items) do
        if first == nil or it.slot < first then
            first = it.slot
        end
        if it.slot > now and (best == nil or it.slot < best) then
            best = it.slot
        end
    end
    fact.sel = best or first or -1
end)

-- The arrows: a grid step; with Shift, a cell and its gap.
on("nudge", function(d)
    local it = by_slot[fact.sel]
    if it == nil then
        return
    end
    local step = (d % 2 == 1) and 88 or grid()
    local dir = math.floor(d / 2)
    local dx = (dir == 0 and -step) or (dir == 1 and step) or 0
    local dy = (dir == 2 and -step) or (dir == 3 and step) or 0
    it.x, it.y = it.x + dx, it.y + dy
    rebuild()
    request("place", it.id, it.x, it.y)
end)

-- ── what plays, the sound, the bar's ─────────────────────────────
on("media_prev", function()
    pcall(sys.call, "media.previous")
end)
on("media_toggle", function()
    pcall(sys.call, "media.toggle")
end)
on("media_next", function()
    pcall(sys.call, "media.next")
end)
on("media_full", function()
    request("player")
end)
starters.media = function()
    watch_once("media", function(v)
        fact["media.has"] = v ~= nil and v.title ~= nil and v.title ~= ""
    end)
end

on("vol_mute", function()
    pcall(sys.call, "audio.mute")
end)
on("vol_step", function(notches)
    pcall(sys.call, "audio.step", 0.05 * (notches or 0))
end)

on("dnd_toggle", function()
    request("dnd")
end)
on("night_toggle", function()
    request("night")
end)
on("kb_next", function()
    request("wm", "switch-layout", "next")
end)
on("ws_go", function(n)
    request("wm", "focus-workspace", math.floor(n))
end)
on("wx_settings", function()
    request("settings")
end)

-- The workspaces: this output's, as its bar is told them.
local function take_wm(raw)
    if not present.workspaces then
        return
    end
    local v = parse(raw, {})
    local list = {}
    for _, w in ipairs(v.workspaces or {}) do
        list[#list + 1] = { n = w.n or 0, active = w.active == true, occupied = w.occupied == true, urgent = w.urgent == true }
    end
    pcall(function()
        model.wsl = list
        text["ws.title"] = (type(v.focus) == "table" and v.focus.title) or ""
    end)
end
on("text:wm.state", take_wm)
table.insert(after_layout, function()
    take_wm(text["wm.state"])
end)

-- ── the calendar and the moon ────────────────────────────────────
local MONTHS = { "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December" }
local DAYS = { "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday" }

local function days_in(month, year)
    local d = ({ 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31 })[month]
    if month == 2 and (year % 4 == 0 and (year % 100 ~= 0 or year % 400 == 0)) then
        d = 29
    end
    return d
end

-- 42 days round the month, weeks from `first` (0 Sunday, 1 Monday).
local function month_grid(year, month, day, weekday, first)
    local wd1 = (weekday - (day - 1)) % 7
    local lead = (wd1 - first) % 7
    local prev_m = month == 1 and 12 or month - 1
    local prev_y = month == 1 and year - 1 or year
    local before = days_in(prev_m, prev_y)
    local here = days_in(month, year)
    local out = {}
    for i = 0, 41 do
        local d = i - lead + 1
        if d < 1 then
            out[#out + 1] = { day = before + d, inm = false, today = false }
        elseif d > here then
            out[#out + 1] = { day = d - here, inm = false, today = false }
        else
            out[#out + 1] = { day = d, inm = true, today = d == day }
        end
    end
    return out
end

-- The moon's phase, 0 new … 0.5 full: days since a new moon (6 January 2000,
-- 18:14 UTC) over the synodic month. Local time is close enough here.
local function moon_phase(y, m, d, hour)
    local jd = 367 * y - math.floor(7 * (y + math.floor((m + 9) / 12)) / 4) + math.floor(275 * m / 9) + d + 1721013.5 + hour / 24
    local p = ((jd - 2451550.1) / 29.530588853) % 1
    return p
end

local function moon_name(p)
    if p < 0.03 or p > 0.97 then return "New moon" end
    if p < 0.22 then return "Waxing crescent" end
    if p < 0.28 then return "First quarter" end
    if p < 0.47 then return "Waxing gibbous" end
    if p < 0.53 then return "Full moon" end
    if p < 0.72 then return "Waning gibbous" end
    if p < 0.78 then return "Last quarter" end
    return "Waning crescent"
end

local last_day = nil
local function take_clock(v)
    if v == nil or v.day == nil then
        return
    end
    local key = string.format("%d-%d-%d", v.year, v.month, v.day)
    if present.moon then
        local p = moon_phase(v.year, v.month, v.day, v.hour or 0)
        pcall(function()
            fact["moon.phase"] = p
            text["moon.name"] = moon_name(p)
        end)
    end
    if present.calendar and key ~= last_day then
        last_day = key
        pcall(function()
            model.cal1 = month_grid(v.year, v.month, v.day, v.weekday, 1)
            model.cal0 = month_grid(v.year, v.month, v.day, v.weekday, 0)
            model.hd1 = { { t = "M" }, { t = "T" }, { t = "W" }, { t = "T" }, { t = "F" }, { t = "S" }, { t = "S" } }
            model.hd0 = { { t = "S" }, { t = "M" }, { t = "T" }, { t = "W" }, { t = "T" }, { t = "F" }, { t = "S" } }
            text["cal.month"] = MONTHS[v.month] .. " " .. tostring(v.year)
            text["cal.weekday"] = DAYS[v.weekday + 1]
        end)
    end
end
starters.calendar = function()
    watch_once("clock", take_clock)
end
starters.moon = function()
    watch_once("clock", take_clock)
end

-- ── the machine's figures: the monitor's histories, the throughput ──
local HISTORY = 45
local cpu_h, mem_h, rx_h = {}, {}, {}

local function push(list, v)
    list[#list + 1] = v
    while #list > HISTORY do
        table.remove(list, 1)
    end
end

local function rate(bytes)
    if bytes >= 1000000 then
        return string.format("%.1f MB/s", bytes / 1000000)
    elseif bytes >= 1000 then
        return string.format("%d KB/s", math.floor(bytes / 1000 + 0.5))
    end
    return string.format("%d B/s", math.floor(bytes + 0.5))
end

local function as_rows(list, scale)
    local out = {}
    for _, v in ipairs(list) do
        out[#out + 1] = { v = math.min(1, v / scale) }
    end
    return out
end

local function take_system(v)
    if v == nil or v.cpu == nil then
        return
    end
    push(cpu_h, v.cpu)
    push(mem_h, v.memory or 0)
    push(rx_h, (v.rx or 0) + (v.tx or 0))
    local most = 1
    for _, r in ipairs(rx_h) do
        most = math.max(most, r)
    end
    pcall(function()
        text["net.down"] = rate(v.rx or 0)
        text["net.up"] = rate(v.tx or 0)
    end)
    if present.monitor then
        pcall(function()
            model.cpuh = as_rows(cpu_h, 1)
            model.memh = as_rows(mem_h, 1)
            model.rxh = as_rows(rx_h, most)
        end)
    end
    if present.netspeed then
        pcall(function()
            model.rxh2 = as_rows(rx_h, most)
        end)
    end
end
starters.monitor = function()
    watch_once("system", take_system)
end
starters.netspeed = function()
    watch_once("system", take_system)
end

-- ── notes ────────────────────────────────────────────────────────
-- A note's text is kept in the scene's own folder, `note-ID.txt`.
local note_ids = {}     -- k → id, as the notes' model is in order
local loaded = {}       -- id → its text as last kept
local pending = {}      -- k → a save waiting

local function note_file(id)
    return "note-" .. id .. ".txt"
end

local function keep_note(k)
    local id = note_ids[k]
    if id == nil then
        return
    end
    local t = text["note." .. k .. ".text"] or ""
    if loaded[id] ~= t then
        loaded[id] = t
        local ok, err = pcall(sys.call, "files.write", note_file(id), t)
        if not ok then
            log("widgets: cannot keep the note", id, err)
        end
    end
    pcall(function()
        fact["note_empty." .. k] = t == ""
    end)
end

local function take_notes()
    if not present.note then
        return
    end
    local list = rows.note or {}
    for k = 0, 3 do
        local r = list[k + 1]
        local id = r and r.id or nil
        if note_ids[k] ~= id then
            note_ids[k] = id
            if id ~= nil then
                if loaded[id] == nil then
                    local ok, t = pcall(sys.ask, "files.read", note_file(id))
                    loaded[id] = (ok and type(t) == "string") and t or ""
                end
                pcall(function()
                    text["note." .. k .. ".text"] = loaded[id]
                    fact["note_empty." .. k] = loaded[id] == ""
                end)
            end
        end
    end
end
table.insert(after_layout, take_notes)

for k = 0, 3 do
    on("text:note." .. k .. ".text", function()
        if pending[k] then
            return
        end
        pending[k] = true
        after(800, function()
            pending[k] = nil
            keep_note(k)
        end)
    end)
end
on("note_done", function(k)
    keep_note(math.floor(k))
end)

-- ── shortcuts ────────────────────────────────────────────────────
local apps = {}         -- lower-case id, its last part, StartupWMClass → entry
local execs = {}        -- slot → { exec, … }

local function index_apps(list)
    apps = {}
    for _, e in ipairs(list or {}) do
        local id = string.lower(e.id or "")
        id = string.gsub(id, "%.desktop$", "")
        apps[id] = apps[id] or e
        local last = string.match(id, "([^%.]+)$")
        if last ~= nil then
            apps[last] = apps[last] or e
        end
        if e.wmclass ~= nil and e.wmclass ~= "" then
            apps[string.lower(e.wmclass)] = apps[string.lower(e.wmclass)] or e
        end
    end
end

local function take_shortcuts()
    if not present.shortcuts then
        return
    end
    local default = parse(text["wid.pinned"], {})
    local list = {}
    execs = {}
    for _, it in ipairs(items) do
        if it.type == "shortcuts" then
            local wanted = it.apps
            if wanted == nil or #wanted == 0 then
                wanted = default
            end
            local entries, ex = {}, {}
            for _, want in ipairs(wanted) do
                local key = string.gsub(string.lower(want), "%.desktop$", "")
                local e = apps[key] or apps[string.match(key, "([^%.]+)$") or key]
                if e ~= nil and #entries < 8 then
                    entries[#entries + 1] = { name = e.local_name or e.name or want, icon = e.icon or "application-x-executable" }
                    ex[#ex + 1] = e.exec
                end
            end
            execs[it.slot] = ex
            list[#list + 1] = {
                id = it.id, title = it.title or it.id, slot = it.slot, x = it.x, y = it.y, w = it.w, h = it.h,
                sz = SIZES[it.size] or 1, size = it.size or "m", sizes = #(it.sizes or { 1 }), o1 = 0, o2 = 0,
                apps = entries,
            }
        end
    end
    set_model("shortcuts", list)
end
table.insert(after_layout, take_shortcuts)
on("text:wid.pinned", take_shortcuts)
starters.shortcuts = function()
    watch_once("apps", function(list)
        index_apps(list)
        take_shortcuts()
    end)
end

on("launch", function(v)
    local slot = math.floor(v / 16)
    local i = math.floor(v % 16) + 1
    local exec = (execs[slot] or {})[i]
    if exec == nil or exec == "" then
        return
    end
    -- This output first, so the window opens here.
    request("launch")
    after(60, function()
        local ok, err = pcall(sys.call, "apps.launch", exec)
        if not ok then
            log("widgets: cannot start", exec, err)
        end
    end)
end)

-- ── plugins' widgets ─────────────────────────────────────────────
-- What each plugin draws (`text plugins.widgets`: {key: {rows, h, segs,
-- marks, name, state}}), every widget's rows in one model with the
-- widget's place among them (`wi`); a press is handed on with the row's
-- place in its own plugin's rows.
local plugin_widgets = {}
local pw_owner = {} -- a row's place in pw_rows → { key, n }
local SAY = {
    ["needs-approval"] = "Approve it in Settings, Plugins",
    failed = "It stopped: see Settings, Plugins",
    restarting = "Starting again…",
    starting = "Starting…",
}

local function take_plugins()
    if not present.plugin then
        return
    end
    local list = rows.plugin or {}
    local out, prows, psegs, pmarks = {}, {}, {}, {}
    pw_owner = {}
    for i, c in ipairs(list) do
        local it = by_slot[c.slot] or {}
        local key = it.plugin or ""
        local w = plugin_widgets[key]
        local row = table.clone(c)
        row.plugin = key
        row.name = (w and w.name) or key
        row.ready = w ~= nil and (w.state == "running" or w.state == "starting") and #(w.rows or {}) > 0
        row.say = if w == nil then "Turn the plugin on in Settings, Plugins" else (SAY[w.state] or "")
        out[i] = row
        if row.ready then
            local cy, ch = -1, 0
            local function place(x)
                x.wi, x.sl, x.ox, x.oy, x.ow, x.oh = i - 1, c.slot, c.x, c.y, c.w, c.h
            end
            for j, r in ipairs(w.rows or {}) do
                if #prows >= 96 then
                    break
                end
                local x = table.clone(r)
                place(x)
                prows[#prows + 1] = x
                pw_owner[#prows - 1] = { key = key, n = j - 1 }
                if r.k == 14 then
                    cy, ch = r.y, r.h
                end
            end
            for _, sg in ipairs(w.segs or {}) do
                if #psegs < 512 then
                    local x = table.clone(sg)
                    place(x)
                    x.cy, x.ch = cy, ch
                    psegs[#psegs + 1] = x
                end
            end
            for _, m in ipairs(w.marks or {}) do
                if #pmarks < 64 then
                    local x = table.clone(m)
                    place(x)
                    x.cy, x.ch = cy, ch
                    pmarks[#pmarks + 1] = x
                end
            end
        end
    end
    model.plugws = out
    model.pw_rows = prows
    model.pw_segs = psegs
    model.pw_marks = pmarks
    -- Their pictures, into the four slots.
    local n = 0
    for _, m in ipairs(pmarks) do
        if m.k == 4 and n < 4 then
            text["pw_pic" .. n] = m.t or ""
            fact["pw_p" .. n .. "wi"] = m.wi
            fact["pw_p" .. n .. "sl"] = m.sl
            fact["pw_p" .. n .. "ox"] = m.ox
            fact["pw_p" .. n .. "oy"] = m.oy
            fact["pw_p" .. n .. "ow"] = m.ow
            fact["pw_p" .. n .. "oh"] = m.oh
            fact["pw_p" .. n .. "cy"] = m.cy
            fact["pw_p" .. n .. "ch"] = m.ch
            fact["pw_p" .. n .. "x"] = m.x or 0
            fact["pw_p" .. n .. "y"] = m.y or 0
            fact["pw_p" .. n .. "w"] = m.w or 0
            fact["pw_p" .. n .. "h"] = m.h or 0
            fact["pw_p" .. n] = true
            n += 1
        end
    end
    for i = n, 3 do
        fact["pw_p" .. i] = false
    end
end
table.insert(after_layout, take_plugins)
on("text:plugins.widgets", function(raw)
    plugin_widgets = parse(raw, {})
    take_plugins()
end)

on("pw_act", function(v)
    local n = math.floor(v / 8)
    local o = pw_owner[n]
    if o ~= nil then
        request("plugin", "act", o.key, "widget", o.n * 8 + v % 8)
    end
end)

on("text:wid.layout", take_layout)
take_layout(text["wid.layout"])
