-- The wallpaper's logic: it carries a change from what the supervisor says
-- (`wall.*`) into the slot under the one shown, and plays the cross-fade:
-- `arm` draws the new one under the old (so its picture loads while the old
-- one still covers it), `go` fades the old one out, `swap` makes the new one
-- the top. Changes that come during a fade wait for its end; only the last
-- of them is shown.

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

local shown = said()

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
    local w = said()
    if w.kind == "picture" and (w.path == nil or w.path == "") then
        return
    end
    if same(w, shown) then
        return
    end
    if busy then
        waiting = true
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

-- The supervisor says several lines at once: look once they are all in.
local pending = false
local function soon()
    if pending then
        return
    end
    pending = true
    after(30, function()
        pending = false
        change()
    end)
end

for _, name in ipairs({ "fact:wall.kind", "fact:wall.r", "fact:wall.g", "fact:wall.b", "text:wall.path" }) do
    on(name, soon)
end

-- What it shows from the start: the shell's own, until told otherwise.
put(0, shown)
