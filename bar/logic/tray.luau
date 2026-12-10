-- The tray: its icons, and the menu of the one asked for. A menu is a tree;
-- a submenu is entered in place, with a row at the top to go back. The
-- menu's sheet is also a plugin's (logic/plugins.luau): `shell.show_menu`
-- shows a menu (its submenus a row's `children`) whose choice goes to the
-- function given.

-- The items in the order the arrangement says (`text arrange.bar_tray`:
-- `tray:ID`, ID the item's own id, and `tray:*` for those it does not name;
-- `text arrange.hidden`: what is not shown); "*" while nothing is arranged.
local function arranged(list)
    local raw = text["arrange.bar_tray"] or "*"
    if raw == "*" then
        return list
    end
    local ok, order = pcall(json.decode, raw)
    if not ok or type(order) ~= "table" then
        return list
    end
    local named = {}
    for _, n in ipairs(order) do
        named[n] = true
    end
    local okh, hidden = pcall(json.decode, text["arrange.hidden"] or "[]")
    if okh and type(hidden) == "table" then
        for _, n in ipairs(hidden) do
            named[n] = true
        end
    end
    local by = {}
    for _, it in ipairs(list) do
        by["tray:" .. tostring(it.id or "")] = it
    end
    local out = {}
    for _, n in ipairs(order) do
        if n == "tray:*" then
            for _, it in ipairs(list) do
                if not named["tray:" .. tostring(it.id or "")] then
                    out[#out + 1] = it
                end
            end
        elseif by[n] ~= nil then
            out[#out + 1] = by[n]
        end
    end
    return out
end

return function(shell)
    local items = {}
    local live = {}
    local owner = nil -- the item whose menu is open
    local chosen = nil -- or what to do with a choice, for a menu not the tray's
    local root, path = {}, {}

    local function show_items()
        items = arranged(live)
        model.tray_items = items
    end
    on("text:arrange.bar_tray", show_items)
    on("text:arrange.hidden", show_items)

    if not sys.watch("tray", function(list)
        live = {}
        for _, it in ipairs(list) do
            if it.status ~= "Passive" then
                live[#live + 1] = it
            end
        end
        show_items()
        -- The menu's owner went away: so does its menu.
        if owner then
            local still_there = false
            for _, it in ipairs(items) do
                if it.key == owner.key then
                    still_there = true
                end
            end
            if not still_there then
                fact.menu_open = false
                owner = nil
            end
        end
    end) then
        log("this system has no tray")
    end

    local function show(list)
        local rows = {}
        if #path > 0 then
            rows[1] = { back = true, label = "‹  Back", enabled = true }
        end
        for _, it in ipairs(list) do
            rows[#rows + 1] = it
        end
        model.menu_rows = rows
        -- The keyboard starts on the first row that can be chosen.
        fact.menu_sel = -1
        for i, r in ipairs(rows) do
            if not r.separator and r.enabled ~= false then
                fact.menu_sel = i - 1
                break
            end
        end
    end

    function shell.show_menu(rows, on_choice)
        owner, root, path, chosen = nil, rows, {}, on_choice
        show(rows)
        fact.menu_open = true
    end

    function shell.tray_activate(k)
        local it = items[k + 1]
        if it then
            pcall(sys.call, "tray.activate", it.key)
        end
    end

    on("tray_activate", shell.tray_activate)

    on("tray_secondary", function(k)
        local it = items[k + 1]
        if it then
            pcall(sys.call, "tray.secondary", it.key)
        end
    end)

    on("tray_scroll", function(v)
        local k = math.floor((v + 5) / 10)
        local d = v - 10 * k
        local it = items[k + 1]
        if it then
            pcall(sys.call, "tray.scroll", it.key, d)
        end
    end)

    on("tray_menu", function(k)
        local it = items[k + 1]
        if not it then
            return
        end
        if fact.menu_open and owner and owner.key == it.key then
            fact.menu_open = false
            return
        end
        local ok, menu = pcall(sys.ask, "tray.menu", it.key)
        if not ok or type(menu) ~= "table" or #menu == 0 then
            -- No menu to read: let the item show its own, if it knows how.
            pcall(sys.call, "tray.context", it.key)
            return
        end
        owner, root, path, chosen = it, menu, {}, nil
        fact.menu_plg = false
        show(menu)
        fact.menu_open = true
    end)

    on("menu_choose", function(i)
        local r = model.menu_rows[i + 1]
        if not r or r.separator or r.enabled == false then
            return
        end
        if r.back then
            table.remove(path)
            show(#path > 0 and path[#path].children or root)
        elseif type(r.children) == "table" and #r.children > 0 then
            path[#path + 1] = r
            show(r.children)
        elseif chosen then
            local f = chosen
            fact.menu_open = false
            f(r)
        else
            if owner then
                pcall(sys.call, "tray.menu_click", owner.key, r.id)
            end
            fact.menu_open = false
        end
    end)

    on("fact:menu_open", function(open)
        if not open then
            owner = nil
            chosen = nil
        end
    end)
end
