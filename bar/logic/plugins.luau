-- Plugins' indicators (modules/plugins.scn). The supervisor says what each
-- plugin shows, already checked (`text plugins.bar`), and whose popup is
-- open (`text plugins.open`); this reads it into the scene's model and
-- sends back what was pressed, as "SEQ plugin VERB KEY …" in `shell.req`
-- (supervisor/src/plugins, `Plugins::scene_request`). An applet's popup is
-- not drawn here: "SEQ plugin popup KEY X Y" asks the supervisor to open
-- (or close) it in the plugins' popup scene (plugpop/), under the
-- indicator. Nothing here runs a plugin's code.

local STATES = { normal = 0, active = 1, attention = 2, warning = 3, busy = 4, idle = 4 }

return function(shell)
    local items = {} -- the indicators, as the supervisor said them
    local open_key = "" -- whose popup is open (the supervisor says)

    local function decode(raw, empty)
        local ok, v = pcall(json.decode, raw or "")
        if ok and type(v) == "table" then
            return v
        end
        return empty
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
    local function show()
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
                open = open_key ~= "" and it.key == open_key,
            }
        end
        model.plg = rows
    end

    on("text:plugins.bar", function(raw)
        said = raw
        show()
    end)
    on("text:arrange.bar_plugins", show)

    on("text:plugins.open", function(key)
        open_key = key or ""
        show()
    end)

    -- Its popup, opened (or closed, if it is open) under the indicator: the
    -- middle of what was pressed and the island's edge, on this bar's
    -- output.
    on("plg_pop", function(k)
        local it = items[k + 1]
        if it and it.applet then
            shell.request("plugin", "popup", it.key, math.round(fact.plg_cx or 0), math.round(fact.plg_py or 0))
        end
    end)

    -- The screen-sampling item (modules/capture.scn): the shell's list of
    -- the plugins that can see the screen, under it.
    on("samp_pop", function()
        shell.request("plugin", "popup", "screen_sampling", math.round(fact.plg_cx or 0), math.round(fact.plg_py or 0))
    end)

    -- Where the item is, for a plugin's popup over the bar to pass presses
    -- on it to the list (plugpop).
    on("samp_at", function()
        shell.request("plugin", "sampling-at", math.round(fact.samp_x or 0), math.round(fact.samp_y or 0),
            math.round(fact.samp_w or 0), math.round(fact.samp_h or 0))
    end)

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
