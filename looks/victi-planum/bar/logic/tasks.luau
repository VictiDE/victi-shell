-- The task buttons, the workspaces and the show-desktop sliver.
--
-- The supervisor's taskbar feed says this output's windows, as one JSON
-- text, `wm.windows`: [{ id, app_id, title, focused, minimized, urgent,
-- ws, shown }] in metator's order (`shown`: on the workspace the output
-- shows), and `[dock] pinned` as `dock.pinned` (the programs kept on the
-- panel, by desktop id). The workspaces come in `wm.state` (as the shell's
-- bar has them). A program is one button whatever app ids its windows
-- have, as VictiDE's dock groups them (logic/programs.luau, the dock's
-- own rules). Only the windows of the shown workspace are on the panel.
--
-- What a button does is asked of metator through the supervisor, by the
-- window's id (`focus-window`, `minimize-window`, `close-window`,
-- `move-window-to-workspace`).

local programs = require("logic/programs")

local function lower(s)
    return string.lower(s or "")
end

local function decode(raw, fallback)
    if raw == nil or raw == "" then
        return fallback
    end
    local ok, v = pcall(json.decode, raw)
    if ok and type(v) == "table" then
        return v
    end
    return fallback
end

local function initial(s)
    local c = string.match(s or "", "[%w]") or "?"
    return string.upper(c)
end

return function(shell)
    local apps = {}
    local idx = programs.index({})
    local windows = {}           -- this output's windows on its shown workspace
    local pinned = {}
    local tasks = {}             -- the buttons: { name, entry, app_ids, wins, … }
    local workspaces = {}        -- every workspace of the output, as metator says
    local hidden_by_us = nil     -- the windows the sliver minimised, to bring back

    local function name_of(t)
        if t.entry then
            local n = t.entry.local_name
            if n == nil or n == "" then
                n = t.entry.name
            end
            if n ~= nil and n ~= "" then
                return n
            end
        end
        return t.app_ids[1] or "?"
    end

    local function build()
        -- One record per app id, in the order the windows come: the dock's
        -- grouping takes those.
        local progs, at = {}, {}
        for _, w in ipairs(windows) do
            local p = at[w.app_id]
            if p == nil then
                p = { app_id = w.app_id, n = 0, focused = false, minimized = 0 }
                at[w.app_id] = p
                progs[#progs + 1] = p
            end
            p.n += 1
            p.focused = p.focused or w.focused
            p.minimized += w.minimized and 1 or 0
        end
        local groups = programs.group(idx, progs)
        local running_of, taken = programs.match_pinned(idx, groups, pinned)
        local out = {}
        local function add(entry, g, kept_id)
            local t = { entry = entry, app_ids = g and g.app_ids or {}, wins = {}, kept = kept_id }
            if g then
                local ids = {}
                for _, a in ipairs(g.app_ids) do
                    ids[a] = true
                end
                for _, w in ipairs(windows) do
                    if ids[w.app_id] then
                        t.wins[#t.wins + 1] = w
                    end
                end
            end
            out[#out + 1] = t
        end
        for _, id in ipairs(pinned) do
            local g = running_of[lower(id)]
            local entry = (g and g.entry) or programs.entry_by_id(idx, id)
            if entry ~= nil or g ~= nil then
                add(entry, g, id)
            end
        end
        for _, g in ipairs(groups) do
            if not taken[g] then
                add(g.entry, g, nil)
            end
        end
        tasks = out
        local rows, run, kept = {}, 0, 0
        for i, t in ipairs(out) do
            if i > 24 then
                break
            end
            local focused, minimized, urgent = nil, true, false
            for _, w in ipairs(t.wins) do
                if w.focused then
                    focused = w
                end
                minimized = minimized and w.minimized
                urgent = urgent or w.urgent
            end
            local title_from = focused or t.wins[1]
            for _, w in ipairs(t.wins) do
                if not w.minimized and title_from == nil then
                    title_from = w
                end
            end
            local name = name_of(t)
            local icon = t.entry and t.entry.icon or ""
            local n = #t.wins
            if n > 0 then
                run += 1
            else
                kept += 1
            end
            rows[i] = {
                key = t.entry and ("desktop:" .. lower(t.entry.id)) or ("app:" .. lower(t.app_ids[1] or "")),
                title = (title_from and title_from.title ~= "" and title_from.title) or name,
                icon = icon,
                has_icon = icon ~= "",
                initial = initial(name),
                n = n,
                active = focused ~= nil,
                minimized = n > 0 and minimized,
                urgent = urgent,
                running = n > 0,
            }
            t.name = name
        end
        model.tasks = rows
        fact.tasks_run = run
        fact.tasks_kept = kept
        if shell.refresh_card then
            shell.refresh_card("task")
            shell.refresh_card("wins")
        end
    end

    -- ── what is said ─────────────────────────────────────────────
    -- Whether a window on screen reaches the panel's edge: the floating
    -- panel settles against it then (bar.scn, `pl_settled`).
    local edges = {}
    local function settle()
        local want = if fact.pl_edge == "top" then "top" else "bottom"
        local touched = false
        for _, e in ipairs(edges) do
            if e == want or e == "both" then
                touched = true
                break
            end
        end
        if fact.pl_settled ~= touched then
            fact.pl_settled = touched
        end
    end
    on("fact:pl_edge", settle)

    -- The pager's outlines: each window with a place, in the cell of its
    -- workspace (`model pgw`: the cell, the box as shares of the cell,
    -- whether it has the focus).
    local placed = {}
    local function outlines()
        local cell = {}
        for i, ws in ipairs(workspaces or {}) do
            cell[ws.n] = i - 1
        end
        local out = {}
        for _, w in ipairs(placed) do
            local c = cell[w.ws]
            if c ~= nil and #out < 24 then
                out[#out + 1] = { cell = c, x = w.box[1], y = w.box[2], w = w.box[3], h = w.box[4], focused = w.focused }
            end
        end
        model.pgw = out
    end

    local function read_windows()
        windows = {}
        edges = {}
        placed = {}
        for _, w in ipairs(decode(text["wm.windows"], {})) do
            if type(w.box) == "table" and #w.box == 4 and type(w.ws) == "number" then
                placed[#placed + 1] = { ws = w.ws, box = w.box, focused = w.focused == true }
            end
            if type(w.edge) == "string" and w.edge ~= "" then
                edges[#edges + 1] = w.edge
            end
            if w.shown ~= false and type(w.id) == "string" then
                windows[#windows + 1] = {
                    id = w.id,
                    app_id = w.app_id or "",
                    title = w.title or "",
                    focused = w.focused == true,
                    minimized = w.minimized == true,
                    urgent = w.urgent == true,
                    ws = w.ws or 0,
                }
            end
        end
        -- What the sliver hid: forgotten once one of them is back by
        -- other means, or gone.
        if hidden_by_us then
            for _, w in ipairs(windows) do
                local state = hidden_by_us.ids[w.id]
                if state == "asked" and w.minimized then
                    hidden_by_us.ids[w.id] = "hidden"
                elseif state == "hidden" and not w.minimized then
                    hidden_by_us = nil
                    break
                end
            end
        end
        settle()
        build()
        outlines()
    end
    on("text:wm.windows", read_windows)

    on("text:dock.pinned", function(raw)
        pinned = {}
        for _, id in ipairs(decode(raw, {})) do
            if type(id) == "string" and id ~= "" then
                pinned[#pinned + 1] = id
            end
        end
        build()
    end)

    if not sys.watch("apps", function(list)
        apps = list or {}
        idx = programs.index(apps)
        build()
        if shell.apps_changed then
            shell.apps_changed(apps)
        end
    end) then
        log("this system has no application list")
    end

    -- The workspaces of this output as metator has them: dynamic, made as
    -- they are needed, with always one empty at the end (with fixed
    -- workspaces, those). The pager shows them all, the empty one at the
    -- end too, so a single workspace in use is two cells. A change of the
    -- workspace shown closes what is open on the panel: what it was about
    -- may be gone from view, and the switch is metator's own, untouched.
    local shown_ws = nil
    local function read_state(raw)
        local state = decode(raw, nil)
        if state == nil then
            return
        end
        workspaces = {}
        local now = nil
        for i, w in ipairs(state.workspaces or {}) do
            local ws = { n = w.n or i, active = w.active == true, occupied = w.occupied == true, urgent = w.urgent == true }
            workspaces[#workspaces + 1] = ws
            if ws.active then
                now = ws.n
            end
        end
        local last = workspaces[#workspaces]
        for _, ws in ipairs(workspaces) do
            ws.last = ws == last and not ws.occupied
        end
        model.ws = workspaces
        outlines()
        if shown_ws ~= nil and now ~= shown_ws and fact.pop ~= "none" then
            shell.close_pop()
        end
        shown_ws = now
    end
    on("text:wm.state", read_state)
    read_state(text["wm.state"])

    on("go_ws", function(n)
        shell.request("wm", "focus-workspace", n)
    end)

    on("ws_scroll", function(d)
        shell.request("wm", if d < 0 then "switch-workspace-up" else "switch-workspace-down")
    end)

    -- ── the buttons ──────────────────────────────────────────────
    local function launch(entry)
        if entry == nil or entry.exec == nil or entry.exec == "" then
            return
        end
        local ok, e = pcall(sys.call, "apps.launch", entry.exec)
        if not ok then
            log("cannot start", entry.name, e)
        end
    end
    shell.launch = launch

    local function newest(t)
        for _, w in ipairs(t.wins) do
            if w.focused then
                return w
            end
        end
        return t.wins[#t.wins]
    end

    on("task_press", function(i)
        local t = tasks[i + 1]
        if t == nil then
            return
        end
        if #t.wins == 0 then
            shell.close_pop()
            launch(t.entry)
        elseif #t.wins == 1 then
            shell.close_pop()
            local w = t.wins[1]
            if w.focused and not w.minimized then
                shell.request("wm", "minimize-window", w.id)
            else
                shell.request("wm", "focus-window", w.id)
            end
        else
            shell.menu_task = t
            shell.open_card("wins")
        end
    end)

    on("task_middle", function(i)
        local t = tasks[i + 1]
        if t == nil then
            return
        end
        local w = newest(t)
        if w then
            shell.request("wm", "close-window", w.id)
        elseif t.entry then
            launch(t.entry)
        end
    end)

    -- The wheel goes through the panel's windows, in the buttons' order.
    on("task_scroll", function(d)
        local all, at = {}, 0
        for _, t in ipairs(tasks) do
            for _, w in ipairs(t.wins) do
                all[#all + 1] = w
                if w.focused then
                    at = #all
                end
            end
        end
        if #all == 0 then
            return
        end
        local k = at + d
        if at == 0 then
            k = if d > 0 then 1 else #all
        end
        k = ((k - 1) % #all) + 1
        shell.request("wm", "focus-window", all[k].id)
    end)

    on("task_menu", function(i)
        local t = tasks[i + 1]
        if t == nil then
            return
        end
        shell.menu_task = t
        shell.open_card("task", shell.card_open() == "task")
    end)

    function shell.task_tip(i)
        local t = tasks[i + 1]
        if t == nil then
            return nil
        end
        local w = newest(t)
        if w and w.title ~= "" and w.title ~= t.name then
            return t.name .. " — " .. w.title
        end
        return t.name
    end

    -- ── a task's cards ───────────────────────────────────────────
    local function still_there(t)
        for _, x in ipairs(tasks) do
            if x == t then
                return true
            end
        end
        -- Rebuilt: the same program's button now.
        for _, x in ipairs(tasks) do
            if (x.entry and t.entry and x.entry.id == t.entry.id) or (x.app_ids[1] ~= nil and x.app_ids[1] == t.app_ids[1]) then
                shell.menu_task = x
                return true
            end
        end
        return false
    end

    local function window_rows(t, out)
        for _, w in ipairs(t.wins) do
            out[#out + 1] = {
                kind = 1, glyph = 11, label = w.title ~= "" and w.title or t.name,
                detail = w.minimized and "Minimised" or "", chosen = w.focused, act = "focus", id = w.id,
            }
        end
    end

    shell.card("wins", {
        width = 320,
        title = "Windows",
        menu = true,
        rows = function()
            local t = shell.menu_task
            if t == nil or not still_there(t) then
                return {}
            end
            t = shell.menu_task
            local out = { { kind = 0, label = t.name or "" } }
            window_rows(t, out)
            return out
        end,
        press = function(r)
            if r.act == "focus" then
                shell.close_pop()
                shell.request("wm", "focus-window", r.id)
            end
        end,
        alt = function(r)
            if r.act == "focus" then
                shell.request("wm", "close-window", r.id)
            end
        end,
    })

    shell.card("task", {
        width = 300,
        title = "Task",
        menu = true,
        rows = function()
            local t = shell.menu_task
            if t == nil or not still_there(t) then
                return {}
            end
            t = shell.menu_task
            local out = {}
            local n = #t.wins
            if n > 1 then
                out[#out + 1] = { kind = 0, label = t.name }
                window_rows(t, out)
                out[#out + 1] = { kind = 4 }
            end
            if t.entry then
                out[#out + 1] = { kind = 7, label = if n > 0 then "New window" else "Open", act = "launch" }
                local kept = t.kept ~= nil
                out[#out + 1] = { kind = 7, label = if kept then "Remove from the panel" else "Keep on the panel", act = if kept then "unpin" else "pin" }
            end
            if n > 0 then
                -- The output's workspaces (by their place, which metator
                -- reads on the window's output), the empty one at the end
                -- as a new workspace.
                local here = t.wins[1].ws
                local moves = 0
                for _, ws in ipairs(workspaces) do
                    if ws.n ~= here and (moves < 8 or ws.last) then
                        if moves == 0 and #out > 0 then
                            out[#out + 1] = { kind = 4 }
                        end
                        out[#out + 1] = {
                            kind = 7, glyph = 14, label = if ws.last then "Move to a new workspace" else ("Move to workspace " .. ws.n),
                            act = "move", ws = ws.n,
                        }
                        moves += 1
                    end
                end
                if #out > 0 then
                    out[#out + 1] = { kind = 4 }
                end
                if n == 1 then
                    local w = t.wins[1]
                    out[#out + 1] = { kind = 7, glyph = 11, label = if w.minimized then "Restore" else "Minimise", act = if w.minimized then "focus" else "minimize", id = w.id }
                end
                out[#out + 1] = { kind = 7, glyph = 13, label = if n > 1 then "Close all " .. n .. " windows" else "Close", act = "close" }
            end
            return out
        end,
        press = function(r)
            local t = shell.menu_task
            if t == nil then
                return
            end
            shell.close_pop()
            if r.act == "launch" then
                launch(t.entry)
            elseif r.act == "pin" and t.entry then
                shell.request("pin", t.entry.id)
            elseif r.act == "unpin" and t.kept then
                shell.request("unpin", t.kept)
            elseif r.act == "move" then
                for _, w in ipairs(t.wins) do
                    shell.request("wm", "move-window-to-workspace", r.ws, "--window", w.id)
                end
            elseif r.act == "minimize" then
                shell.request("wm", "minimize-window", r.id)
            elseif r.act == "focus" then
                shell.request("wm", "focus-window", r.id)
            elseif r.act == "close" then
                for _, w in ipairs(t.wins) do
                    shell.request("wm", "close-window", w.id)
                end
            end
        end,
    })

    -- ── show the desktop ─────────────────────────────────────────
    -- Every window shown on this output is minimised; the next press brings
    -- them back (the one that had the focus last, so it has it again).
    on("show_desktop", function()
        local up = {}
        for _, w in ipairs(windows) do
            if not w.minimized then
                up[#up + 1] = w
            end
        end
        if #up > 0 then
            hidden_by_us = { ids = {} }
            local order = {}
            local focused = nil
            for _, w in ipairs(up) do
                hidden_by_us.ids[w.id] = "asked"
                if w.focused then
                    focused = w.id
                else
                    order[#order + 1] = w.id
                end
                shell.request("wm", "minimize-window", w.id)
            end
            if focused then
                order[#order + 1] = focused
            end
            hidden_by_us.order = order
        elseif hidden_by_us and hidden_by_us.order then
            local order = hidden_by_us.order
            hidden_by_us = nil
            for _, id in ipairs(order) do
                shell.request("wm", "focus-window", id)
            end
        end
    end)

    -- For the menu: the programs kept, and keeping one.
    function shell.pinned()
        return pinned
    end
    function shell.all_apps()
        return apps
    end

    read_windows()
end
