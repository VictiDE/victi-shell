-- The screenshot tool's logic: the windows offered, and what is asked of the
-- supervisor (`shot.req`, "SEQ WORDS…"). The region itself is the scene's
-- (its rules follow the pointer and the keys); this only reads it out when
-- it is taken.

local seq = 0
local function request(...)
    seq += 1
    local words = { tostring(seq) }
    for _, w in ipairs({ ... }) do
        words[#words + 1] = tostring(w)
    end
    text["shot.req"] = table.concat(words, " ")
end

local function close()
    fact.shown = false
    fact.dragging = false
end

on("begin", function()
    local list = json.decode(text["shot.windows"]) or {}
    local rows = {}
    for _, w in ipairs(list) do
        rows[#rows + 1] = {
            id = w.id,
            title = (w.title ~= nil and w.title ~= "") and w.title or "Untitled window",
            app = w.app or "",
            icon = w.app or "",
            x = w.x or -1,
            y = w.y or -1,
            w = w.w or 0,
            h = w.h or 0,
            focused = w.focused and true or false,
            stack = w.stack or 0,
        }
    end
    if fact["shot.geometry"] then
        -- The topmost last, so its zone is the one on top.
        table.sort(rows, function(a, b)
            return a.stack < b.stack
        end)
    end
    model.wins = rows
    fact.row = 0
    -- With places, the focused window is lit first (the arrows move on from it).
    local lit = -1
    if fact["shot.geometry"] then
        for i, r in ipairs(rows) do
            if r.focused then
                lit = i - 1
            end
        end
        if lit < 0 and #rows > 0 then
            lit = #rows - 1
        end
    end
    fact.hov = lit
    -- A new pick starts with nothing chosen (but the next display keeps the mode).
    if not fact.shown then
        fact.has_sel = false
    end
    fact.dragging = false
    fact.shown = true
end)

on("take", function()
    if fact["has_sel"] then
        local ax, ay, bx, by = fact.ax, fact.ay, fact.bx, fact.by
        local x, y = math.min(ax, bx), math.min(ay, by)
        local w, h = math.abs(bx - ax), math.abs(by - ay)
        request("region", math.floor(x + 0.5), math.floor(y + 0.5), math.floor(w + 0.5), math.floor(h + 0.5))
    else
        request("output")
    end
    close()
end)

on("take_output", function()
    request("output")
    close()
end)

on("take_window", function(i)
    local w = model.wins[(i or 0) + 1]
    if w == nil then
        return
    end
    request("window", w.id)
    close()
end)

on("cancel", function()
    request("cancel")
    close()
end)

on("next_output", function()
    fact.has_sel = false
    request("next")
end)

on("set_mode", function(m)
    if m == 2 then
        request("output")
        close()
        return
    end
    local mode = m == 1 and "window" or "region"
    fact["shot.mode"] = mode
    request("mode", mode)
end)
