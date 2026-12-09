-- Planum's wallpaper logic: VictiDE's own (wallpaper/wallpaper.luau, below
-- as it is there), and the desktop's menu handed to this output's panel.

-- The wallpaper's logic: it carries a change from what the supervisor says
-- (`wall.*`) into the slot under the one shown, and plays the cross-fade:
-- `arm` draws the new one under the old (so its picture loads while the old
-- one still covers it), `go` fades the old one out, `swap` makes the new one
-- the top. Changes that come during a fade wait for its end; only the last
-- of them is shown.
--
-- The supervisor ends every batch of lines with `fact wall.told true`, and
-- the logic looks only then: facts reach it through the render thread and
-- texts straight away, so looking a moment after the first line (as it once
-- did, 30 ms) could see a new path with the old kind, or, at the start, the
-- scene's own defaults (the gradient) as if they had been said.
--
-- Before the supervisor has said anything the scene shows a plain colour
-- (the scene's own `wall.r/g/b`), not the gradient: the first plain choice
-- is put on top at once (a cut), the first picture fades in over the colour.

local top = 0 -- which slot is on top (the scene's `top_1`)
local busy = false
local waiting = false
local LOAD = 350 -- ms the new picture gets to load before the old one fades
local FADE = 800 -- ms of the fade, and a little more

local function said()
    return {
        kind = fact["wall.kind"],
        r = fact["wall.r"],
        g = fact["wall.g"],
        b = fact["wall.b"],
        path = text["wall.path"],
    }
end

-- What is shown; nil until the supervisor has said.
local shown = nil

local function same(a, b)
    if a.kind ~= b.kind then
        return false
    end
    if a.kind == "picture" then
        return a.path == b.path
    end
    if a.kind == "color" then
        return math.abs(a.r - b.r) < 0.001 and math.abs(a.g - b.g) < 0.001 and math.abs(a.b - b.b) < 0.001
    end
    return true
end

local function put(slot, w)
    local n = "slot." .. tostring(slot) .. "."
    fact[n .. "kind"] = w.kind
    fact[n .. "r"] = w.r
    fact[n .. "g"] = w.g
    fact[n .. "b"] = w.b
    text[n .. "path"] = w.path
end

local change

local function done()
    busy = false
    if waiting then
        waiting = false
        change()
    end
end

change = function()
    if not fact["wall.told"] then
        return
    end
    local w = said()
    if w.kind == "picture" and (w.path == nil or w.path == "") then
        return
    end
    if shown ~= nil and same(w, shown) then
        return
    end
    if busy then
        waiting = true
        return
    end
    if shown == nil and w.kind ~= "picture" then
        -- The first word, nothing to load: shown at once.
        shown = w
        put(top, w)
        return
    end
    busy = true
    shown = w
    local under = 1 - top
    put(under, w)
    emit("arm")
    after(LOAD, function()
        emit("go")
        after(FADE, function()
            emit("swap")
            top = under
            done()
        end)
    end)
end

-- The supervisor's batch is all in once its last line is.
on("fact:wall.told", function()
    change()
end)

-- What it shows from the start: the plain colour, until told otherwise.
put(0, {
    kind = "color",
    r = fact["wall.r"],
    g = fact["wall.g"],
    b = fact["wall.b"],
    path = "",
})

-- A right press on the desktop: the panel of this output opens the
-- desktop's menu where it was.
on("desk_at", function(v)
    local output = text["wall.output"]
    if output == nil or output == "" then
        log("the desktop's menu: no output said yet")
        return
    end
    local ok, e = pcall(sys.call, "say", "victi-bar-" .. output, "emit desk_menu " .. tostring(math.floor(v)))
    if not ok then
        log("the panel of", output, "did not take the desktop's menu:", e)
    end
end)
