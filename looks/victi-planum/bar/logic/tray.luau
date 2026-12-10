-- The tray: the status notifier items (scaena's `tray` service), those that
-- say they are passive behind the arrow (`tray_hidden`, a card of their
-- own), and an item's menu as a card (its dbusmenu, read with
-- `tray.menu`): a submenu is entered in place, with a row to go back.

return function(shell)
    local items, hidden = {}, {}
    local live = {}
    local owner = nil -- the item whose menu is open
    local root, path = {}, {}

    local function find(key)
        for _, it in ipairs(items) do
            if it.key == key then
                return it
            end
        end
        for _, it in ipairs(hidden) do
            if it.key == key then
                return it
            end
        end
        return nil
    end

    -- The items in the arrangement's order (logic/arrange.luau): on the
    -- panel, and behind the arrow; of those neither place names, the
    -- passive ones behind the arrow.
    local function show_items()
        items = shell.tray_order("panel_tray", live, function(it)
            return it.status ~= "Passive"
        end)
        hidden = shell.tray_order("panel_tray_more", live, function(it)
            return it.status == "Passive"
        end)
        model.tray_items = items
        model.tray_hidden = hidden
    end
    shell.on_arranged(function()
        show_items()
        shell.refresh_card("extra")
    end)

    if not sys.watch("tray", function(list)
        live = list or {}
        show_items()
        if owner and find(owner.key) == nil then
            owner = nil
            if shell.card_open() == "trayitem" then
                shell.close_pop()
            end
        end
        shell.refresh_card("extra")
    end) then
        log("this system has no tray")
    end

    local function activate(it)
        if it then
            pcall(sys.call, "tray.activate", it.key)
        end
    end

    local function open_menu(it)
        if not it then
            return
        end
        if shell.card_open() == "trayitem" and owner and owner.key == it.key then
            shell.close_pop()
            return
        end
        local ok, menu = pcall(sys.ask, "tray.menu", it.key)
        if not ok or type(menu) ~= "table" or #menu == 0 then
            -- No menu to read: the item shows its own, if it knows how.
            pcall(sys.call, "tray.context", it.key)
            return
        end
        owner, root, path = it, menu, {}
        shell.open_card("trayitem", true)
    end

    on("tray_activate", function(k)
        shell.close_pop()
        activate(items[k + 1])
    end)
    on("tray_secondary", function(k)
        local it = items[k + 1]
        if it then
            pcall(sys.call, "tray.secondary", it.key)
        end
    end)
    on("tray_scroll", function(v)
        local k = math.floor((v + 5) / 10)
        local it = items[k + 1]
        if it then
            pcall(sys.call, "tray.scroll", it.key, v - 10 * k)
        end
    end)
    on("tray_menu", function(k)
        open_menu(items[k + 1])
    end)
    on("hidden_toggle", function()
        shell.open_card("extra")
    end)

    function shell.tray_tip(k)
        local it = items[k + 1]
        return it and it.title or nil
    end

    -- A menu's label as the program wrote it, its mnemonic's underscore out.
    local function plain(s)
        s = string.gsub(s or "", "__", "\1")
        s = string.gsub(s, "_", "")
        return (string.gsub(s, "\1", "_"))
    end

    shell.card("trayitem", {
        width = 260,
        title = "Menu",
        menu = true,
        rows = function()
            local list = #path > 0 and path[#path].children or root
            local out = {}
            if #path > 0 then
                out[1] = { kind = 7, label = "‹  Back", act = "back" }
            end
            for _, r in ipairs(list or {}) do
                if r.separator then
                    out[#out + 1] = { kind = 4 }
                else
                    local subs = type(r.children) == "table" and #r.children or 0
                    out[#out + 1] = {
                        kind = 7, label = plain(r.label), on = r.checked == true or (type(r.checked) == "number" and r.checked > 0), level = subs,
                        active = r.enabled ~= false, item = r,
                    }
                end
            end
            return out
        end,
        press = function(row)
            if row.act == "back" then
                table.remove(path)
                shell.refresh_card("trayitem")
            elseif row.item and (row.level or 0) > 0 then
                path[#path + 1] = row.item
                shell.refresh_card("trayitem")
            elseif row.item and owner then
                pcall(sys.call, "tray.menu_click", owner.key, row.item.id)
                shell.close_pop()
            end
        end,
        closed = function()
            owner = nil
        end,
    })

    shell.card("extra", {
        width = 260,
        title = "Hidden icons",
        rows = function()
            local out = {}
            for _, it in ipairs(hidden) do
                out[#out + 1] = { kind = 1, glyph = 20, icon = it.icon, label = it.title ~= "" and it.title or it.key, key = it.key }
            end
            if #out == 0 then
                out[1] = { kind = 6, label = "No hidden icons" }
            end
            return out
        end,
        press = function(row)
            shell.close_pop()
            activate(find(row.key))
        end,
        alt = function(row)
            open_menu(find(row.key))
        end,
    })
end
