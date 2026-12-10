-- A plugin's popup under a shell look (plugpop.scn): the popup the
-- supervisor opened (`pop.key`, its rows in `plugins.popups`) into the
-- scene's models, the keyboard along its controls, and what is pressed
-- back to the supervisor in `pop.req`. Nothing here runs a plugin's code;
-- the keyboard's rules are bar/logic/plugins.luau's.

local seq = 0
local function request(...)
    seq += 1
    local words = { tostring(seq) }
    for _, w in ipairs({ ... }) do
        words[#words + 1] = tostring(w)
    end
    text["pop.req"] = table.concat(words, " ")
end

local popups = {}
local rows = {}

-- A canvas's pictures (marks of kind 4: the path of a file the supervisor
-- keeps) into the scene's four picture slots; the rest emptied.
local function show_pictures(marks)
    local n = 0
    for _, m in ipairs(marks or {}) do
        if m.k == 4 and n < 4 then
            text["plg_pic" .. n] = m.t or ""
            fact["plg_p" .. n .. "x"] = m.x or 0
            fact["plg_p" .. n .. "y"] = m.y or 0
            fact["plg_p" .. n .. "w"] = m.w or 0
            fact["plg_p" .. n .. "h"] = m.h or 0
            fact["plg_p" .. n] = true
            n += 1
        end
    end
    for i = n, 3 do
        fact["plg_p" .. i] = false
    end
end

local function decode(raw)
    local ok, v = pcall(json.decode, raw or "")
    if ok and type(v) == "table" then
        return v
    end
    return {}
end

-- The open popup's window thumbnails (`text plugins.thumbs`: whose popup,
-- and for each of its thumbnail rows in order the file of its picture or
-- the app whose icon a blank plate shows). The supervisor decides what is
-- live; this only places it.
local thumbs = { key = "", t = {} }

-- Its thumbnail rows (kind 15) into the scene's eight slots, each on its
-- row's plate; the rest emptied.
local function show_thumbs(key)
    local n = 0
    local mine = thumbs.key == key
    for _, r in ipairs(rows) do
        if r.k == 15 and n < 8 then
            local t = (mine and thumbs.t and thumbs.t[n + 1]) or {}
            local p = t.p or ""
            text["plg_th" .. n] = p
            text["plg_tn" .. n] = t.app or ""
            fact["plg_tl" .. n] = t.live == true and p ~= ""
            fact["plg_t" .. n .. "y"] = r.y or 0
            fact["plg_t" .. n .. "h"] = r.h or 0
            fact["plg_t" .. n .. "c"] = (r.c or 0) > 0
            fact["plg_t" .. n] = true
            n += 1
        end
    end
    for i = n, 7 do
        fact["plg_t" .. i] = false
        fact["plg_tl" .. i] = false
        text["plg_th" .. i] = ""
    end
end

-- The stops: row × 8 + what (lib/kit.scn).
local function stops()
    local s = {}
    for i, r in ipairs(rows) do
        local n = (i - 1) * 8
        if r.k == 5 or r.k == 6 or r.k == 7 or r.k == 9 or r.k == 10 or r.k == 15 then
            s[#s + 1] = n
        elseif r.k == 8 then
            for b = 1, math.clamp(r.bs or 0, 0, 4) do
                s[#s + 1] = n + b
            end
        end
    end
    return s
end

local function row_of(k)
    return rows[k // 8 + 1]
end

local shown_key = "" -- whose popup is shown (another one starts afresh)

local function show()
    local key = text["pop.key"] or ""
    local p = popups[key]
    local open = key ~= "" and (text["pop.screen"] or "") ~= "" and p ~= nil
    if not open then
        shown_key = ""
        rows = {}
        model.plg_rows = {}
        model.plg_segs = {}
        model.plg_marks = {}
        show_pictures({})
        show_thumbs("")
        fact.plg_cy = -1
        fact.shown = false
        return
    end
    rows = p.rows or {}
    model.plg_rows = rows
    model.plg_segs = p.segs or {}
    model.plg_marks = p.marks or {}
    show_pictures(p.marks)
    show_thumbs(key)
    local cy, ch = -1, 0
    for _, r in ipairs(rows) do
        if r.k == 14 then
            cy, ch = r.y, r.h
        end
    end
    fact.plg_cy = cy
    fact.plg_ch = ch
    if fact.pf >= 0 and (rows[fact.pf + 1] == nil or rows[fact.pf + 1].k ~= 10) then
        fact.pf = -1
    end
    if not fact.shown or key ~= shown_key then
        fact.shown = true
        shown_key = key
        -- The keyboard is on its first control from the start: the popup
        -- has the keyboard while it is open.
        fact.pf = -1
        fact.pk = stops()[1] or -1
    end
end

on("text:plugins.popups", function(raw)
    popups = decode(raw)
    show()
end)
on("text:pop.key", show)
on("text:pop.screen", show)
on("text:plugins.thumbs", function(raw)
    local v = decode(raw)
    thumbs = { key = v.key or "", t = v.t or {} }
    show_thumbs(text["pop.key"] or "")
end)

local function write_in(i)
    local r = rows[i + 1]
    if r == nil or r.k ~= 10 then
        return
    end
    text.plg_text = r.t or ""
    fact.pf_y = (r.y or 0) + (r.h or 0) / 2
    fact.pf_card = (r.c or 0) > 0
    fact.pk = i * 8
    fact.pf = i
end

on("plg_act", function(n)
    local r = row_of(n)
    if r ~= nil and r.k == 10 and n % 8 == 0 then
        write_in(n // 8)
        return
    end
    fact.pf = -1
    request("plugin", "act", text["pop.key"], "popup", n)
end)

on("plg_key", function(dir)
    local s = stops()
    if #s == 0 then
        return
    end
    local at = nil
    for i, k in ipairs(s) do
        if k == fact.pk then
            at = i
        end
    end
    local key = text["pop.key"]
    if dir == 0 then
        local r = row_of(fact.pk)
        if r == nil or at == nil then
            return
        end
        if r.k == 10 then
            write_in(fact.pk // 8)
        elseif r.k ~= 6 then
            request("plugin", "act", key, "popup", fact.pk)
        end
        return
    end
    local r = at and row_of(fact.pk)
    if dir == 2 or dir == -2 then
        if r ~= nil and r.k == 6 then
            request("plugin", "act", key, "popup", fact.pk + if dir > 0 then 6 else 5)
            return
        end
        if r == nil or r.k ~= 8 then
            return
        end
        local nxt = s[at + dir // 2]
        if nxt ~= nil and nxt // 8 == fact.pk // 8 then
            fact.pk = nxt
        end
        return
    end
    fact.pf = -1
    if at == nil then
        at = if dir > 0 then 0 else #s + 1
    end
    local to = at + dir
    if to < 1 then
        to = #s
    elseif to > #s then
        to = 1
    end
    fact.pk = s[to]
end)

on("plg_write", function()
    local i = fact.pf
    local r = rows[i + 1]
    if r == nil or r.k ~= 10 then
        return
    end
    local hex = string.gsub(text.plg_text or "", ".", function(c)
        return string.format("%02x", string.byte(c))
    end)
    request("plugin", "field", text["pop.key"], "popup", i * 8, hex)
end)

on("pop_close", function()
    request("close")
end)

on("pop_samp", function()
    request("sampling")
end)

-- A plugin's keyboard mode: its panel's rows into the model, shown while
-- the supervisor names its output; a press outside it ends the mode.
local function show_mode()
    local rows_ = decode(text["km.rows"])
    model.km_rows = rows_
    fact.km_n = #rows_
    fact.km_on = (text["km.screen"] or "") ~= ""
end

on("text:km.rows", show_mode)
on("text:km.screen", show_mode)

on("km_close", function()
    request("keymode", "close")
end)
