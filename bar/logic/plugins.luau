-- Plugins' indicators and applets (modules/plugins.scn, plgsheet.scn). The
-- supervisor says what each plugin shows, already checked and laid out
-- (`text plugins.bar`, `text plugins.popups`); this reads it into the
-- scene's models and sends back what was pressed, as
-- "SEQ plugin VERB KEY …" in `shell.req` (supervisor/src/plugins,
-- `Plugins::scene_request`). Nothing here runs a plugin's code.

local STATES = { normal = 0, active = 1, attention = 2, warning = 3, busy = 4, idle = 4 }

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

return function(shell)
    local items = {} -- the indicators, as the supervisor said them
    local popups = {}
    local opened = nil -- the key whose applet the plugin was told is open

    local function decode(raw, empty)
        local ok, v = pcall(json.decode, raw or "")
        if ok and type(v) == "table" then
            return v
        end
        return empty
    end

    -- ── the keyboard in its sheet ────────────────────────────────
    -- Its stops, in order: row × 8 + what (lib/kit.scn): a switch, a
    -- slider, a button, a list's item and a field are one each; a row of
    -- buttons is one per button.
    local shown_rows = {}
    local function stops()
        local s = {}
        for i, r in ipairs(shown_rows) do
            local n = (i - 1) * 8
            if r.k == 5 or r.k == 6 or r.k == 7 or r.k == 9 or r.k == 10 then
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
        return shown_rows[k // 8 + 1]
    end

    local function stop_writing()
        if fact.pf >= 0 then
            fact.pf = -1
        end
    end

    -- Writing in the field of row `i` (0-based): its words to the input.
    local function write_in(i)
        local r = shown_rows[i + 1]
        if r == nil or r.k ~= 10 then
            return
        end
        text.plg_text = r.t or ""
        fact.pf_y = (r.y or 0) + (r.h or 0) / 2
        fact.pf_card = (r.c or 0) > 0
        fact.pk = i * 8
        fact.pf = i
    end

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
        if dir == 0 then
            local r = row_of(fact.pk)
            if r == nil or at == nil then
                return
            end
            if r.k == 10 then
                write_in(fact.pk // 8)
            elseif r.k ~= 6 and opened ~= nil then
                shell.request("plugin", "act", opened, "popup", fact.pk)
            end
            return
        end
        local r = at and row_of(fact.pk)
        -- Left and Right: a slider's step, or the next button of a row.
        if dir == 2 or dir == -2 then
            if r ~= nil and r.k == 6 and opened ~= nil then
                shell.request("plugin", "act", opened, "popup", fact.pk + if dir > 0 then 6 else 5)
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
        stop_writing()
        if at == nil then
            at = if dir > 0 then 0 else #s + 1
        end
        -- Tab and Shift+Tab go round; Up and Down stop at the ends.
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
        local r = shown_rows[i + 1]
        if opened == nil or r == nil or r.k ~= 10 then
            return
        end
        -- Its words as hex: every byte as it was written, spaces too.
        local hex = string.gsub(text.plg_text or "", ".", function(c)
            return string.format("%02x", string.byte(c))
        end)
        shell.request("plugin", "field", opened, "popup", i * 8, hex)
    end)

    -- The open applet's rows, canvas and height into the sheet's models.
    local function show_popup()
        local it = items[(fact.plg_slot or 0) + 1]
        local p = it and popups[it.key]
        if p == nil then
            shown_rows = {}
            fact.pf = -1
            model.plg_rows = {}
            model.plg_segs = {}
            model.plg_marks = {}
            show_pictures({})
            fact.plg_body = 0
            fact.plg_cy = -1
            return
        end
        local rows = p.rows or {}
        shown_rows = rows
        model.plg_rows = rows
        -- A field written in that is no longer one: written in no more.
        if fact.pf >= 0 and (rows[fact.pf + 1] == nil or rows[fact.pf + 1].k ~= 10) then
            fact.pf = -1
        end
        model.plg_segs = p.segs or {}
        model.plg_marks = p.marks or {}
        show_pictures(p.marks)
        fact.plg_body = p.h or 0
        -- Opened from the keyboard: the ring starts on its first stop.
        if fact.kb and fact.pk < 0 and fact.pf < 0 then
            fact.pk = stops()[1] or -1
        end
        local cy, ch = -1, 0
        for _, r in ipairs(rows) do
            if r.k == 14 then
                cy, ch = r.y, r.h
            end
        end
        fact.plg_cy = cy
        fact.plg_ch = ch
        text.plg_name = it.name or it.key
        text.plg_glyph = it.glyph or ""
    end

    -- Which applet is open, told to its plugin when it changes.
    local function opened_now()
        local it = items[(fact.plg_slot or 0) + 1]
        local now = nil
        if fact.sheet == "plg" and it ~= nil and it.applet then
            now = it.key
        end
        if now ~= opened then
            fact.pk = -1
            fact.pf = -1
            if opened ~= nil then
                shell.request("plugin", "close", opened)
            end
            if now ~= nil then
                shell.request("plugin", "open", now)
            end
            opened = now
        end
        show_popup()
    end

    -- The indicators in the order the arrangement says (`text
    -- arrange.bar_plugins`: `plugin:ID` in order; one it leaves out is not
    -- shown); "*" (the scene's own value) while nothing is arranged.
    local function arranged(list)
        local raw = text["arrange.bar_plugins"] or "*"
        if raw == "*" then
            return list
        end
        local order = decode(raw, nil)
        if type(order) ~= "table" then
            return list
        end
        local by = {}
        for _, it in ipairs(list) do
            by["plugin:" .. tostring(it.key or "")] = it
        end
        local out = {}
        for _, name in ipairs(order) do
            if by[name] ~= nil then
                out[#out + 1] = by[name]
                by[name] = nil
            end
        end
        return out
    end

    local said = "[]"
    local function show_indicators()
        items = arranged(decode(said, {}))
        local rows = {}
        for i, it in ipairs(items) do
            if i > 8 then
                break
            end
            rows[i] = {
                key = it.key or "",
                name = it.name or it.key or "",
                glyph = it.glyph or "",
                label = it.text or "",
                tip = it.tip or "",
                has_label = (it.text or "") ~= "",
                has_tip = (it.tip or "") ~= "",
                state = STATES[it.state or "normal"] or 0,
                applet = it.applet == true,
                has_menu = type(it.menu) == "table" and #it.menu > 0,
            }
        end
        model.plg = rows
        -- The open applet's plugin went away: so does its sheet.
        if fact.sheet == "plg" and items[(fact.plg_slot or 0) + 1] == nil then
            fact.sheet = "none"
        end
        opened_now()
    end
    on("text:plugins.bar", function(raw)
        said = raw
        show_indicators()
    end)
    on("text:arrange.bar_plugins", show_indicators)

    on("text:plugins.popups", function(raw)
        popups = decode(raw, {})
        show_popup()
    end)

    on("fact:sheet", opened_now)
    on("fact:plg_slot", opened_now)

    local BUTTONS = { [0] = "left", [1] = "middle", [2] = "right" }
    on("plg_press", function(n)
        local it = items[n // 4 + 1]
        if it then
            shell.request("plugin", "press", it.key, BUTTONS[n % 4] or "left")
        end
    end)

    on("plg_scroll", function(v)
        local k = math.floor((v + 5) / 10)
        local it = items[k + 1]
        if it then
            shell.request("plugin", "scroll", it.key, v - 10 * k)
        end
    end)

    on("plg_act", function(n)
        local r = row_of(n)
        if r ~= nil and r.k == 10 and n % 8 == 0 then
            write_in(n // 8)
            return
        end
        stop_writing()
        if opened ~= nil then
            shell.request("plugin", "act", opened, "popup", n)
        end
    end)

    -- Its menu, on the tray menu's sheet: a choice goes to the plugin.
    on("plg_menu", function(k)
        local it = items[k + 1]
        if not it or type(it.menu) ~= "table" or #it.menu == 0 then
            return
        end
        if fact.menu_open and fact.menu_plg and fact.plg_slot == k then
            fact.menu_open = false
            return
        end
        -- A submenu (an item's `items`) opens in place, as the tray's.
        local function rows_of(list)
            local rows = {}
            for i, m in ipairs(list) do
                rows[i] = {
                    id = m.id or "",
                    label = m.label or "",
                    separator = m.separator == true,
                    enabled = m.enabled ~= false,
                    checked = m.checked or -1,
                    children = if type(m.items) == "table" and #m.items > 0 then rows_of(m.items) else 0,
                }
            end
            return rows
        end
        local rows = rows_of(it.menu)
        fact.menu_plg = true
        local key = it.key
        shell.show_menu(rows, function(r)
            if r.id ~= nil and r.id ~= "" then
                shell.request("plugin", "choose", key, r.id)
            end
        end)
    end)
end
