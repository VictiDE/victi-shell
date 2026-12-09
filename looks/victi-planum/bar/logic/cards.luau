-- The panel's cards: one open at a time (`fact pop`: none, menu, cal or
-- card; for a card, `fact pop_what` says which). A card is rows of data
-- (bar/parts/cards.scn draws them): each piece of the panel registers its
-- cards with `shell.card(name, spec)`, where `spec` has
--
--   width   the card's width at the default text size
--   title   what the card is, read out
--   rows()  its rows now: records with `kind`, `label`, `detail`, `level`,
--           `on`, `glyph`, `icon`, `active`, `chosen` (see cards.scn), and
--           whatever the card's own functions want to find on them again
--           (`act`, an id…), which the scene never sees
--   press(row), alt(row), set(row, v), side(row, dir)   what they do
--   opened(), closed()                                  as it opens, closes
--
-- `shell.open_card(name, keep, at)` opens one (or closes it if it is the
-- one open, unless `keep`); `at` = {x, y}: at that point (its top left)
-- rather than from the panel,
-- `shell.refresh_card(name)` writes its rows again when what they show
-- changed (only while it is open), `shell.close_pop()` closes whatever is
-- open. Nothing here draws.

return function(shell)
    local specs = {}
    local rows = {}            -- the open card's rows, with their own fields
    local open_name = nil

    local function presses(r)
        local k = r.kind or 1
        return (k == 1 or k == 2 or k == 3 or k == 5 or k == 7) and r.active ~= false
    end

    -- What the scene's model takes: every field it has, filled.
    local function shown(r)
        local detail = r.detail or ""
        return {
            kind = r.kind or 1,
            label = r.label or "",
            detail = detail,
            two = detail ~= "",
            level = r.level or 0,
            on = r.on == true,
            glyph = r.glyph or 0,
            active = r.active ~= false,
            chosen = r.chosen == true,
            icon = r.icon or "",
        }
    end

    local function write()
        local out = {}
        for i, r in ipairs(rows) do
            if i > 28 then
                break
            end
            out[i] = shown(r)
        end
        model.ap = out
    end

    local function first_stop()
        for i, r in ipairs(rows) do
            if presses(r) then
                return i - 1
            end
        end
        return -1
    end

    function shell.card(name, spec)
        specs[name] = spec
    end

    function shell.close_pop()
        local was = open_name
        open_name = nil
        fact.pop = "none"
        fact.pop_what = "none"
        fact.pop_y = -1
        if was and specs[was] and specs[was].closed then
            specs[was].closed()
        end
        if shell.pop_closed then
            shell.pop_closed()
        end
    end

    -- The calendar and the menu are the scene's own; they open through here
    -- so that one thing is open at a time.
    function shell.open_pop(which)
        if fact.pop == which then
            shell.close_pop()
            return false
        end
        if open_name then
            shell.close_pop()
        end
        fact.tip_on = false
        fact.pop = which
        return true
    end

    function shell.open_card(name, keep, at)
        local spec = specs[name]
        if spec == nil then
            return
        end
        if at then
            -- Somewhere else: open there, whatever was open.
            keep = true
            fact.pop_from = at.x
            fact.pop_y = at.y
        else
            fact.pop_y = -1
        end
        if open_name == name and not keep then
            shell.close_pop()
            return
        end
        if open_name and open_name ~= name then
            local was = specs[open_name]
            open_name = nil
            if was and was.closed then
                was.closed()
            end
        end
        open_name = name
        rows = spec.rows() or {}
        -- An applet's popup is about 24 grid units wide (432 px); a menu
        -- as wide as it asks.
        fact.ap_w = if spec.menu then (spec.width or 320) else math.max(spec.width or 0, 432)
        text.ap_title = spec.title or ""
        -- An applet's popup has a header (its title, a configure button
        -- when it has a Settings page); a menu has none.
        fact.ap_menu = spec.menu == true
        fact.ap_conf = (spec.page or "") ~= ""
        write()
        fact.ap_sel = first_stop()
        fact.tip_on = false
        fact.pop = "card"
        fact.pop_what = name
        if spec.opened then
            spec.opened()
        end
    end

    function shell.refresh_card(name)
        if open_name ~= name then
            return
        end
        rows = specs[name].rows() or {}
        write()
        if fact.ap_sel >= #rows then
            fact.ap_sel = first_stop()
        end
    end

    function shell.card_open()
        return open_name
    end

    on("pop_close", shell.close_pop)

    -- The header's configure button: Settings on the applet's page.
    on("ap_configure", function()
        local spec = open_name and specs[open_name]
        if spec and (spec.page or "") ~= "" then
            shell.close_pop()
            shell.request("settings", spec.page)
        end
    end)

    local function row_of(i)
        local r = rows[(i or -1) + 1]
        if r == nil or open_name == nil then
            return nil, nil
        end
        return r, specs[open_name]
    end

    on("ap_press", function(i)
        local r, spec = row_of(i)
        if r and presses(r) and spec.press then
            fact.ap_sel = i
            spec.press(r)
        end
    end)

    on("ap_alt", function(i)
        local r, spec = row_of(i)
        if r and spec.alt then
            spec.alt(r)
        end
    end)

    on("ap_set", function(v)
        local i = math.floor(v)
        local r, spec = row_of(i)
        if r and r.kind == 3 and r.active ~= false and spec.set then
            local level = math.clamp((v - i) / 0.999, 0, 1)
            -- Shown at once; the service's report follows.
            r.level = level
            write()
            spec.set(r, level)
        end
    end)

    local function move(dir)
        if #rows == 0 then
            return
        end
        local at = fact.ap_sel
        for _ = 1, #rows do
            at += dir
            if at < 0 then
                at = #rows - 1
            elseif at >= #rows then
                at = 0
            end
            if presses(rows[at + 1]) then
                fact.ap_sel = at
                return
            end
        end
    end
    on("ap_move", move)

    on("ap_side", function(dir)
        local r, spec = row_of(fact.ap_sel)
        if r == nil then
            return
        end
        if r.kind == 3 and r.active ~= false and spec.set then
            local level = math.clamp((r.level or 0) + 0.05 * dir, 0, 1)
            r.level = level
            write()
            spec.set(r, level)
        elseif spec.side then
            spec.side(r, dir)
        end
    end)
end
