-- Planum's places as the supervisor arranges them (places.toml at the
-- look's root; victi-session's docs/looks.md, "Places and items"): each
-- place's items in order (`text arrange.PLACE`, a JSON list of names) and
-- what is not shown that VictiDE makes itself (`text arrange.hidden`: a
-- tray item, a plugin's indicator). "*", the scene's own value, while
-- nothing is said: then each place is as Planum has it.
--
-- `shell.place(name, default)` is a place's list, `shell.hidden_set()` the
-- names not shown, `shell.on_arranged(f)` calls f whenever one changes, and
-- `shell.tray_order(place, live, keep)` puts the tray's items in a place's
-- order (`tray:*` the ones no place names, of those `keep` keeps).

local PLACES = { "panel_start", "panel_middle", "panel_end", "panel_status", "panel_tray", "panel_tray_more", "menu_footer",
                 "menu_more", "desktop_menu" }

return function(shell)
    local listeners = {}

    function shell.place(name, default)
        local raw = text["arrange." .. name] or "*"
        if raw == "*" then
            return default
        end
        local ok, v = pcall(json.decode, raw)
        if ok and type(v) == "table" then
            return v
        end
        return default
    end

    function shell.hidden_set()
        local out = {}
        local ok, v = pcall(json.decode, text["arrange.hidden"] or "[]")
        if ok and type(v) == "table" then
            for _, n in ipairs(v) do
                out[n] = true
            end
        end
        return out
    end

    function shell.on_arranged(f)
        listeners[#listeners + 1] = f
    end

    -- The tray's items of a place, in its order: `tray:ID` where it is,
    -- `tray:*` the items no place of the tray names and that are not hidden
    -- (of those, the ones `keep` says).
    function shell.tray_order(name, live, keep)
        local order = shell.place(name, { "tray:*" })
        local named = shell.hidden_set()
        for _, p in ipairs({ "panel_tray", "panel_tray_more" }) do
            for _, n in ipairs(shell.place(p, { "tray:*" })) do
                named[n] = true
            end
        end
        local by = {}
        for _, it in ipairs(live) do
            by["tray:" .. tostring(it.id or "")] = it
        end
        local out = {}
        for _, n in ipairs(order) do
            if n == "tray:*" then
                for _, it in ipairs(live) do
                    if not named["tray:" .. tostring(it.id or "")] and keep(it) then
                        out[#out + 1] = it
                    end
                end
            elseif by[n] ~= nil then
                out[#out + 1] = by[n]
            end
        end
        return out
    end

    local function fire()
        for _, f in ipairs(listeners) do
            f()
        end
    end
    for _, p in ipairs(PLACES) do
        on("text:arrange." .. p, fire)
    end
    on("text:arrange.hidden", fire)
end
