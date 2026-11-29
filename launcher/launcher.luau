-- The launcher's logic: which applications match what is typed, in which
-- order, and opening the chosen one.
--
-- Matching is fuzzy: every word typed must be found in an entry, as a whole
-- prefix of its name (best), the start of a word in it, anywhere in it, or
-- as letters in order with gaps (worst); its generic name, keywords,
-- comment and desktop id count too, for less. Entries opened before rise
-- with how often and how lately (kept in the scene's own folder,
-- history.json). With nothing typed, the ones used most lately come first,
-- then the rest by name.

local MAX = 8 -- the model's size

local apps = {}
local history = {} -- id → { n = times opened, t = last time (s) }
local seq = 0

local ok, saved = pcall(sys.ask, "files.read", "history.json", "json")
if ok and type(saved) == "table" then
    history = saved
end

local function lower(s)
    return string.lower(s or "")
end

-- How well `word` matches `s` (both lower case); 0 if it does not. With
-- `loose`, letters in order with gaps count too (for names only: in a
-- sentence almost any letters are in order somewhere).
local function match(word, s, loose)
    if s == "" or word == "" then
        return 0
    end
    local at = string.find(s, word, 1, true)
    if at == 1 then
        return 100 - math.min(#s - #word, 20) * 0.5
    end
    if at then
        -- The start of a word in it scores better than the middle of one.
        local before = string.sub(s, at - 1, at - 1)
        if before == " " or before == "-" or before == "_" or before == "." or before == "/" then
            return 80
        end
        return 60
    end
    if not loose or #word < 2 then
        return 0
    end
    -- Letters in order, with gaps: fewer and shorter gaps are better, and
    -- too many is no match.
    local pos, gaps, last = 1, 0, 0
    for i = 1, #word do
        local c = string.sub(word, i, i)
        local found = string.find(s, c, pos, true)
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

-- How much an entry's use lifts it.
local function used(id)
    local h = history[id]
    if not h then
        return 0
    end
    local age = os.time() - (h.t or 0)
    local recent = (age < 3600 and 30) or (age < 86400 and 20) or (age < 7 * 86400 and 10) or 0
    return math.log(1 + (h.n or 0), 2) * 12 + recent
end

local function score(words, a)
    local name = lower(a.local_name ~= "" and a.local_name or a.name)
    local others = {
        { lower(a.name), 0.95 },
        { lower(a.generic_name), 0.7 },
        { lower(a.keywords), 0.6 },
        { lower(a.id), 0.5 },
        { lower(a.comment), 0.4 },
    }
    local total = 0
    for _, w in ipairs(words) do
        local best = match(w, name, true)
        for _, o in ipairs(others) do
            best = math.max(best, match(w, o[1]) * o[2])
        end
        if best <= 0 then
            return 0
        end
        total += best
    end
    return total + used(a.id)
end

local function detail(a)
    if a.generic_name ~= nil and a.generic_name ~= "" then
        return a.generic_name
    end
    return a.comment or ""
end

local current = {}

local function filter()
    local q = lower(text.query)
    local words = {}
    for w in string.gmatch(q, "%S+") do
        words[#words + 1] = w
    end
    local ranked = {}
    for _, a in ipairs(apps) do
        local s
        if #words == 0 then
            s = used(a.id)
        else
            s = score(words, a)
        end
        if #words == 0 or s > 0 then
            ranked[#ranked + 1] = { a = a, s = s }
        end
    end
    table.sort(ranked, function(x, y)
        if x.s ~= y.s then
            return x.s > y.s
        end
        return lower(x.a.local_name or x.a.name) < lower(y.a.local_name or y.a.name)
    end)
    current = {}
    local hits = {}
    for i = 1, math.min(#ranked, MAX) do
        local a = ranked[i].a
        current[i] = a
        hits[i] = {
            name = (a.local_name ~= nil and a.local_name ~= "") and a.local_name or a.name,
            detail = detail(a),
            icon = a.icon or "",
            has_icon = (a.icon or "") ~= "",
            terminal = a.terminal == true,
        }
    end
    model.hits = hits
    fact.sel = 0
    fact.matched = #ranked
    fact.searching = #words > 0
end

if not sys.watch("apps", function(list)
    apps = list
    fact.total = #list
    filter()
end) then
    log("this system has no application list")
end

on("text:query", filter)

on("launch", function(i)
    local a = current[i + 1]
    if not a then
        return
    end
    if a.terminal then
        -- The terminal is the shell's setting: the supervisor starts it.
        seq += 1
        text["launch.req"] = tostring(seq) .. " term " .. a.exec
    else
        local done, err = pcall(sys.call, "apps.launch", a.exec)
        if not done then
            log("cannot launch", a.name, err)
        end
    end
    local h = history[a.id] or { n = 0, t = 0 }
    h.n = (h.n or 0) + 1
    h.t = os.time()
    history[a.id] = h
    pcall(sys.call, "files.write", "history.json", history)
    fact.shown = false
    shown_changed(false)
end)

-- Closed: the field is empty again for the next time, and once it has
-- faded the surface leaves the monitor (`launcher.where`, see the scene).
local leaving = nil
-- (A rule's change is heard here; the logic's own is passed by hand.)
function shown_changed(open)
    if leaving then
        cancel(leaving)
        leaving = nil
    end
    if not open then
        text.query = ""
        leaving = after(300, function()
            leaving = nil
            if not fact.shown then
                text["launcher.where"] = ""
            end
        end)
    end
    filter()
end
on("fact:shown", shown_changed)
