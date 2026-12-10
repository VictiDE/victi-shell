-- The application menu (bar/parts/menu.scn): its categories, the
-- programs of the one chosen, the search, and what a row does.
--
-- The search asks every source in `sources`, in order, and lists what each
-- finds under its name: the applications (as VictiDE's launcher matches
-- them: every word typed in the name, best as its start, then in the
-- generic name, the keywords, the id, the comment), then Settings' pages.
-- Another piece adds a source with `shell.add_search_source({ name, find })`,
-- `find(words, query)` giving rows `{ name, detail, icon, run }`.
--
-- Favourites are the programs kept on the panel (`[dock] pinned`): a star
-- on a row keeps one there, or takes it off.

local CATEGORIES = {
    { key = "Network", name = "Internet", icon = "applications-internet" },
    { key = "Office", name = "Office", icon = "applications-office" },
    { key = "Graphics", name = "Graphics", icon = "applications-graphics" },
    { key = "AudioVideo", name = "Multimedia", icon = "applications-multimedia", also = { "Audio", "Video" } },
    { key = "Development", name = "Development", icon = "applications-development" },
    { key = "Education", name = "Education", icon = "applications-education" },
    { key = "Science", name = "Science", icon = "applications-science" },
    { key = "Game", name = "Games", icon = "applications-games" },
    { key = "Utility", name = "Utilities", icon = "applications-utilities", also = { "Accessories" } },
    { key = "Settings", name = "Settings", icon = "preferences-desktop" },
    { key = "System", name = "System", icon = "applications-system" },
}

-- Settings' pages (victi-config's catalog: each page's id and title), with
-- words a person may search them by.
local PAGES = {
    { "appearance", "Appearance", "theme dark light accent colour color font look scheme contrast motion" },
    { "displays", "Displays", "screen monitor resolution scale refresh arrange outputs night light" },
    { "keyboard", "Keyboard", "layout keys repeat input language" },
    { "pointer", "Mouse & touchpad", "mouse touchpad pointer cursor scroll" },
    { "windows", "Windows", "window manager mode tiling stacking scrolling focus" },
    { "shortcuts", "Shortcuts", "keys bindings hotkeys" },
    { "rules", "Window rules", "rules windows" },
    { "bar", "Bar & notifications", "panel bar notifications dock launcher clock" },
    { "screenshots", "Screenshots & clipboard", "screenshot capture clipboard" },
    { "widgets", "Widgets", "desktop widgets weather" },
    { "default-apps", "Default apps", "browser mail default applications" },
    { "lock", "Lock & power", "lock screen power idle suspend sleep session" },
    { "privacy", "Privacy", "sharing screen recording privacy" },
    { "network", "Network", "wifi wi-fi wired vpn internet airplane" },
    { "bluetooth", "Bluetooth", "bluetooth devices pairing" },
    { "advanced", "Advanced", "advanced" },
    { "about", "About", "about version system computer" },
}

local function lower(s)
    return string.lower(s or "")
end

-- How well `word` matches `s` (both lower case); 0 if it does not; with
-- `loose`, letters in order with gaps count too (VictiDE's launcher's rule).
local function match(word, s, loose)
    if s == "" or word == "" then
        return 0
    end
    local at = string.find(s, word, 1, true)
    if at == 1 then
        return 100 - math.min(#s - #word, 20) * 0.5
    end
    if at then
        local before = string.sub(s, at - 1, at - 1)
        if before == " " or before == "-" or before == "_" or before == "." or before == "/" then
            return 80
        end
        return 60
    end
    if not loose or #word < 2 then
        return 0
    end
    local pos, gaps, last = 1, 0, 0
    for i = 1, #word do
        local found = string.find(s, string.sub(word, i, i), pos, true)
        if not found then
            return 0
        end
        if last > 0 and found > last + 1 then
            gaps += found - last - 1
        end
        last = found
        pos = found + 1
    end
    if gaps > 2 * #word then
        return 0
    end
    return math.max(40 - gaps * 3, 10)
end

local function name_of(a)
    if (a.local_name or "") ~= "" then
        return a.local_name
    end
    return a.name or ""
end

local function detail_of(a)
    if (a.generic_name or "") ~= "" then
        return a.generic_name
    end
    return a.comment or ""
end

local function initial(s)
    return string.upper(string.match(s or "", "[%w]") or "?")
end

local function words_of(q)
    local out = {}
    for w in string.gmatch(lower(q), "%S+") do
        out[#out + 1] = w
    end
    return out
end

return function(shell)
    local apps = {}
    local cats = {}          -- { name, icon, glyph, list = function() }
    local rows = {}          -- what the list shows, with what each does
    local sources = {}

    -- ── the sources the search asks ──────────────────────────────
    function shell.add_search_source(src)
        sources[#sources + 1] = src
    end

    shell.add_search_source({
        name = "Applications",
        find = function(words)
            local found = {}
            for _, a in ipairs(apps) do
                local name = lower(name_of(a))
                local others = {
                    { lower(a.name), 0.95 }, { lower(a.generic_name), 0.7 }, { lower(a.keywords), 0.6 },
                    { lower(a.id), 0.5 }, { lower(a.comment), 0.4 },
                }
                local total = 0
                for _, w in ipairs(words) do
                    local best = match(w, name, true)
                    for _, o in ipairs(others) do
                        best = math.max(best, match(w, o[1]) * o[2])
                    end
                    if best <= 0 then
                        total = 0
                        break
                    end
                    total += best
                end
                if total > 0 then
                    found[#found + 1] = { score = total, app = a }
                end
            end
            table.sort(found, function(x, y)
                if x.score ~= y.score then
                    return x.score > y.score
                end
                return lower(name_of(x.app)) < lower(name_of(y.app))
            end)
            local out = {}
            for i, f in ipairs(found) do
                if i > 30 then
                    break
                end
                out[i] = shell.app_row(f.app)
            end
            return out
        end,
    })

    shell.add_search_source({
        name = "Settings",
        find = function(words)
            local out = {}
            for _, p in ipairs(PAGES) do
                local hay = lower(p[2] .. " " .. p[3])
                local all = #words > 0
                for _, w in ipairs(words) do
                    if match(w, hay, false) <= 0 then
                        all = false
                        break
                    end
                end
                if all then
                    local page = p[1]
                    out[#out + 1] = {
                        name = p[2], detail = "Settings", kind = 1,
                        run = function()
                            shell.request("settings", page)
                        end,
                    }
                end
            end
            return out
        end,
    })

    -- ── rows ─────────────────────────────────────────────────────
    local function is_fav(a)
        for _, id in ipairs(shell.pinned()) do
            if lower(id) == lower(a.id) then
                return true
            end
        end
        return false
    end

    function shell.app_row(a)
        local name = name_of(a)
        return {
            name = name, detail = detail_of(a), icon = a.icon or "", kind = 0, app = a,
            run = function()
                shell.launch(a)
            end,
        }
    end

    local function write(list)
        rows = list
        local out = {}
        for i, r in ipairs(list) do
            if i > 64 then
                break
            end
            local detail = r.detail or ""
            out[i] = {
                name = r.name or "", detail = detail, two = detail ~= "", icon = r.icon or "",
                has_icon = (r.icon or "") ~= "", initial = initial(r.name), kind = r.kind or 0,
                fav = r.app ~= nil and is_fav(r.app),
            }
        end
        model.mrows = out
        -- The first row that opens something.
        fact.msel = 0
        for i, r in ipairs(list) do
            if (r.kind or 0) ~= 2 then
                fact.msel = i - 1
                break
            end
        end
    end

    local function category_rows(c)
        local out = {}
        if c == nil then
            return out
        end
        if c.glyph == 1 then
            for _, id in ipairs(shell.pinned()) do
                for _, a in ipairs(apps) do
                    if lower(a.id) == lower(id) then
                        out[#out + 1] = shell.app_row(a)
                        break
                    end
                end
            end
            return out
        end
        for _, a in ipairs(apps) do
            if c.glyph == 2 or c.has(a) then
                out[#out + 1] = shell.app_row(a)
            end
        end
        table.sort(out, function(x, y)
            return lower(x.name) < lower(y.name)
        end)
        return out
    end

    local function show()
        local q = text.mq or ""
        local words = words_of(q)
        fact.msearch = #words > 0
        if #words == 0 then
            local c = cats[(fact.mcat or 0) + 1]
            local list = category_rows(c)
            write(list)
            text.m_empty = if c and c.glyph == 1 then "No favourites yet: a program's star keeps it here" else "Nothing here"
        else
            local list = {}
            for _, src in ipairs(sources) do
                local ok, found = pcall(src.find, words, q)
                if ok and type(found) == "table" and #found > 0 then
                    list[#list + 1] = { name = src.name, kind = 2 }
                    for _, r in ipairs(found) do
                        list[#list + 1] = r
                    end
                elseif not ok then
                    log("menu: the search source", src.name, "failed:", found)
                end
            end
            write(list)
            text.m_empty = "Nothing matches “" .. q .. "”"
        end
        shell.menu_where()
    end

    -- Where the chosen row is in the list, for the scene to keep it in view.
    function shell.menu_where()
        local ui = (fact.font_size or 11) / 11
        local y = 0
        for i, r in ipairs(rows) do
            local h = if (r.kind or 0) == 2 then math.floor(28 * ui + 0.5) else math.floor(48 * ui + 0.5)
            if i - 1 == fact.msel then
                fact.msel_top = y
                fact.msel_h = h
                return
            end
            y += h
        end
    end

    local function build_cats()
        local present = {}
        for _, a in ipairs(apps) do
            local list = ";" .. (a.categories or "") .. ";"
            for _, c in ipairs(CATEGORIES) do
                local hit = string.find(list, ";" .. c.key .. ";", 1, true) ~= nil
                for _, other in ipairs(c.also or {}) do
                    hit = hit or string.find(list, ";" .. other .. ";", 1, true) ~= nil
                end
                if hit then
                    present[c.key] = true
                end
            end
        end
        cats = {
            { name = "Favourites", icon = "", glyph = 1 },
            { name = "All applications", icon = "", glyph = 2 },
        }
        for _, c in ipairs(CATEGORIES) do
            if present[c.key] then
                local keys = { c.key }
                for _, other in ipairs(c.also or {}) do
                    keys[#keys + 1] = other
                end
                cats[#cats + 1] = {
                    name = c.name, icon = c.icon, glyph = 0,
                    has = function(a)
                        local list = ";" .. (a.categories or "") .. ";"
                        for _, k in ipairs(keys) do
                            if string.find(list, ";" .. k .. ";", 1, true) then
                                return true
                            end
                        end
                        return false
                    end,
                }
            end
        end
        local out = {}
        for i, c in ipairs(cats) do
            if i > 16 then
                break
            end
            out[i] = { name = c.name, icon = c.icon, glyph = c.glyph }
        end
        model.cats = out
        if (fact.mcat or 0) >= #cats then
            fact.mcat = 1
        end
    end

    function shell.apps_changed(list)
        apps = {}
        for _, a in ipairs(list or {}) do
            apps[#apps + 1] = a
        end
        build_cats()
        if fact.pop == "menu" then
            show()
        end
    end

    -- ── who ──────────────────────────────────────────────────────
    local ok, user = pcall(sys.ask, "env", "USER")
    local me = (ok and type(user) == "string" and user ~= "") and user or "You"
    text["me.name"] = me
    text["me.initial"] = initial(me)

    -- ── opening, choosing, opening a program ─────────────────────
    local function open()
        text.mq = ""
        -- Favourites when there are some, else every program.
        fact.mcat = if #shell.pinned() > 0 then 0 else 1
        show()
    end

    on("menu_toggle", function()
        if shell.open_pop("menu") then
            open()
        end
    end)

    on("menu_open", function()
        if fact.pop ~= "menu" and shell.open_pop("menu") then
            open()
        end
    end)

    on("menu_close", function()
        if fact.pop == "menu" then
            shell.close_pop()
        end
    end)

    on("text:mq", function()
        if fact.pop == "menu" then
            show()
        end
    end)

    on("menu_cat", function(c)
        if c ~= fact.mcat and cats[c + 1] then
            fact.mcat = c
            show()
        end
    end)

    on("menu_cat_step", function(d)
        local c = math.clamp((fact.mcat or 0) + d, 0, #cats - 1)
        if c ~= fact.mcat then
            fact.mcat = c
            show()
        end
    end)

    on("menu_step", function(d)
        if #rows == 0 then
            return
        end
        local at = fact.msel or 0
        for _ = 1, #rows do
            at = (at + d) % #rows
            if (rows[at + 1].kind or 0) ~= 2 then
                break
            end
        end
        fact.msel = at
        shell.menu_where()
    end)

    on("fact:msel", function()
        shell.menu_where()
    end)

    on("menu_launch", function(i)
        local r = rows[(i or -1) + 1]
        if r == nil or (r.kind or 0) == 2 or r.run == nil then
            return
        end
        shell.close_pop()
        r.run()
    end)

    on("menu_fav", function(i)
        local r = rows[(i or -1) + 1]
        if r == nil or r.app == nil then
            return
        end
        if is_fav(r.app) then
            -- As it is written in [dock] pinned.
            for _, id in ipairs(shell.pinned()) do
                if lower(id) == lower(r.app.id) then
                    shell.request("unpin", id)
                end
            end
        else
            shell.request("pin", r.app.id)
        end
    end)

    -- The star follows [dock] pinned as it comes back.
    on("text:dock.pinned", function()
        if fact.pop == "menu" then
            local sel = fact.msel
            show()
            fact.msel = math.min(sel, math.max(#rows - 1, 0))
        end
    end)

    on("menu_settings", function()
        shell.close_pop()
        shell.request("settings")
    end)

    local SESSION = { "lock", "logout", "suspend", "reboot", "poweroff" }
    on("menu_session", function(k)
        local action = SESSION[(k or -1) + 1]
        if action then
            shell.close_pop()
            shell.request("session", action)
        end
    end)

    -- ── the foot: the places `menu_footer` and `menu_more` ────────
    -- Each a session's button (its number as `menu_session` takes it), a
    -- plugin's indicator (pressed as on the panel) or a space.
    local ACTIONS = {
        menu_lock = { glyph = 0, label = "Lock" },
        menu_logout = { glyph = 1, label = "Log out" },
        menu_sleep = { glyph = 2, label = "Sleep" },
        menu_restart = { glyph = 3, label = "Restart" },
        menu_shutdown = { glyph = 4, label = "Shut down" },
    }
    local foot, more = {}, {}
    local function show_foot()
        foot, more = {}, {}
        for _, n in ipairs(shell.place("menu_footer", { "menu_sleep", "menu_restart", "menu_shutdown" })) do
            local a = ACTIONS[n]
            if a ~= nil then
                foot[#foot + 1] = { kind = 0, glyph = a.glyph, label = a.label, name = n }
            elseif string.sub(n, 1, 7) == "plugin:" then
                local e = shell.plugin_indicator and shell.plugin_indicator(string.sub(n, 8))
                if e ~= nil then
                    foot[#foot + 1] = { kind = 1, glyph = 0, label = e.label or "", name = n, entry = e }
                end
            elseif string.sub(n, 1, 7) == "spacer:" then
                foot[#foot + 1] = { kind = 2, glyph = 0, label = "", name = n }
            end
            if #foot >= 6 then
                break
            end
        end
        for _, n in ipairs(shell.place("menu_more", { "menu_lock", "menu_logout" })) do
            local a = ACTIONS[n]
            if a ~= nil and #more < 5 then
                more[#more + 1] = { glyph = a.glyph, label = a.label, name = n }
            end
        end
        local rows = {}
        for i, f in ipairs(foot) do
            rows[i] = { kind = f.kind, glyph = f.glyph, label = f.label }
        end
        model.foot = rows
        local mrows = {}
        for i, m in ipairs(more) do
            mrows[i] = { glyph = m.glyph, label = m.label }
        end
        model.fmore = mrows
    end
    show_foot()
    shell.on_arranged(show_foot)
    shell.plugins_changed = show_foot
    on("foot_press", function(i)
        local f = foot[(i or -1) + 1]
        if f == nil then
            return
        end
        if f.kind == 0 then
            shell.close_pop()
            shell.request("session", SESSION[f.glyph + 1])
        elseif f.kind == 1 and f.entry and f.entry.press then
            shell.close_pop()
            f.entry.press()
        end
    end)
    on("more_press", function(i)
        local m = more[(i or -1) + 1]
        if m ~= nil then
            shell.close_pop()
            shell.request("session", SESSION[m.glyph + 1])
        end
    end)

    -- The applications as they were before this piece was loaded.
    shell.apps_changed(shell.all_apps())

    on("menu_escape", function()
        if (text.mq or "") ~= "" then
            text.mq = ""
            show()
        else
            shell.close_pop()
        end
    end)
end
