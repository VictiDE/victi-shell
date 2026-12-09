-- Plugins' indicators and applets (modules/plugins.scn, plgsheet.scn). The
-- supervisor says what each plugin shows, already checked and laid out
-- (`text plugins.bar`, `text plugins.popups`); this reads it into the
-- scene's models and sends back what was pressed, as
-- "SEQ plugin VERB KEY …" in `shell.req` (supervisor/src/plugins,
-- `Plugins::scene_request`). Nothing here runs a plugin's code.

local STATES = { normal = 0, active = 1, attention = 2, warning = 3, busy = 4 }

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

    -- The open applet's rows, canvas and height into the sheet's models.
    local function show_popup()
        local it = items[(fact.plg_slot or 0) + 1]
        local p = it and popups[it.key]
        if p == nil then
            model.plg_rows = {}
            model.plg_segs = {}
            model.plg_marks = {}
            fact.plg_body = 0
            fact.plg_cy = -1
            return
        end
        local rows = p.rows or {}
        model.plg_rows = rows
        model.plg_segs = p.segs or {}
        model.plg_marks = p.marks or {}
        fact.plg_body = p.h or 0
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

    on("text:plugins.bar", function(raw)
        items = decode(raw, {})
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
    end)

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
        local rows = {}
        for i, m in ipairs(it.menu) do
            rows[i] = {
                id = m.id or "",
                label = m.label or "",
                separator = m.separator == true,
                enabled = m.enabled ~= false,
                checked = m.checked or -1,
                children = 0,
            }
        end
        fact.menu_plg = true
        local key = it.key
        shell.show_menu(rows, function(r)
            if r.id ~= nil and r.id ~= "" then
                shell.request("plugin", "choose", key, r.id)
            end
        end)
    end)
end
