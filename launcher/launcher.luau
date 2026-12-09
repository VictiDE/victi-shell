-- The launcher's logic: which applications match what is typed, in which
-- order, and opening the chosen one; and the files the supervisor finds
-- for the same words (`text files.q` and `files.req` out, `text files.hits` back: rows to
-- show, never paths), below them.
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

-- The supervisor's files: the words ("SEQ WORDS…" in `files.q`), requests
-- ("SEQ WORDS…" in `files.req`), and what it last said.
local fseq = 0
local function words_for_files(q)
    fseq += 1
    text["files.q"] = tostring(fseq) .. " " .. q
end
local function ask(...)
    fseq += 1
    local words = { tostring(fseq) }
    for _, w in ipairs({ ... }) do
        words[#words + 1] = tostring(w)
    end
    text["files.req"] = table.concat(words, " ")
end

local fround = 0 -- the supervisor's list the rows are of
local fcomplete = {} -- what Tab puts in the field, by row

local function trim(s)
    return (string.gsub(s or "", "^%s+", ""):gsub("%s+$", ""))
end

local function ago(t)
    local s = os.time() - (t or 0)
    if not t or t <= 0 then
        return ""
    elseif s < 60 then
        return "now"
    elseif s < 3600 then
        return tostring(s // 60) .. " min ago"
    elseif s < 86400 then
        return tostring(s // 3600) .. " h ago"
    elseif os.date("%Y", t) == os.date("%Y") then
        return os.date("%d %b", t)
    end
    return os.date("%d %b %Y", t)
end

-- The plugins that search: the same words ("SEQ WORDS…" in
-- `plugins.q`), only while one does; their results back in
-- `plugins.hits`, a choice out in `plugins.req` ("SEQ result KEY ID").
local pseq = 0
local presults = {} -- the results shown, with their plugin and id
local function words_for_plugins(q)
    if not fact["plugins.search"] then
        return
    end
    pseq += 1
    text["plugins.q"] = tostring(pseq) .. " " .. q
end

-- Each answer names the words it answers: one to words typed before is
-- dropped (a slow provider's), and the rows shown stay until the answer to
-- the words now comes, so they do not flicker at each key; a row is
-- chosen only while it answers the words now.
local pwords = ""
on("text:plugins.hits", function(raw)
    local ok, v = pcall(json.decode, raw)
    if not ok or type(v) ~= "table" or type(v.q) ~= "string" then
        return
    end
    if trim(v.q) ~= trim(text.query) then
        return
    end
    local rows = {}
    presults = {}
    pwords = trim(v.q)
    if pwords ~= "" then
        for i, h in ipairs(v.hits or {}) do
            if i > 8 then
                break
            end
            rows[i] = { title = h.title or "", subtitle = h.subtitle or "", glyph = h.glyph or "" }
            presults[i] = { key = h.key or "", id = h.id or "" }
        end
    end
    model.phits = rows
end)

on("choose_result", function(i)
    local r = presults[i + 1]
    if not r or r.key == "" or pwords ~= trim(text.query) then
        return
    end
    pseq += 1
    text["plugins.req"] = tostring(pseq) .. " result " .. r.key .. " " .. r.id
    fact.shown = false
    shown_changed(false)
end)

local function show_files(list)
    local rows = {}
    fcomplete = {}
    for i, h in ipairs(list) do
        local when = ago(h.t)
        rows[i] = {
            pre = h.pre or "",
            mid = h.mid or "",
            post = h.post or "",
            place = h["where"] or "",
            when = when,
            glyph = h.g or "",
            say = (h.say or "") .. (when ~= "" and (", modified " .. when) or ""),
        }
        fcomplete[i] = h.complete or ""
    end
    model.found = rows
end

on("text:files.hits", function(raw)
    local ok, v = pcall(json.decode, raw)
    if not ok or type(v) ~= "table" then
        return
    end
    -- Rows for words no longer in the field are not shown.
    if trim(v.q) ~= trim(text.query) then
        return
    end
    fround = v.gen or 0
    show_files(v.hits or {})
end)

local function filter()
    local q = lower(text.query)
    local words = {}
    for w in string.gmatch(q, "%S+") do
        words[#words + 1] = w
    end
    -- A path being typed: files only.
    local path = string.sub(q, 1, 1) == "/" or string.sub(q, 1, 2) == "~/"
    fact.pathmode = path
    local ranked = {}
    for _, a in ipairs(path and {} or apps) do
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
    -- The files for these words come a moment later (in milliseconds),
    -- replacing those of the words before, which stay until then rather
    -- than the section closing and opening again at every key.
    words_for_files(text.query or "")
    words_for_plugins(text.query or "")
    if trim(text.query) == "" then
        model.phits = {}
        presults = {}
    end
end

if not sys.watch("apps", function(list)
    apps = list
    fact.total = #list
    filter()
end) then
    log("this system has no application list")
end

on("text:query", filter)

local launch_seq = 0

on("launch", function(i)
    local a = current[i + 1]
    if not a then
        return
    end
    -- The output this was opened on takes the focus first, so the window
    -- opens there (the supervisor answers `launch.req`, as the dock's
    -- `launch`). Then scaena starts the entry, with an activation token;
    -- one that runs in a terminal opens in `[launcher] terminal`, which the
    -- supervisor gives this scene as `--terminal`.
    launch_seq += 1
    text["launch.req"] = tostring(launch_seq)
    local exec, name = a.exec, a.name
    after(60, function()
        local done, err = pcall(sys.call, "apps.launch", exec)
        if not done then
            log("cannot launch", name, err)
        end
    end)
    local h = history[a.id] or { n = 0, t = 0 }
    h.n = (h.n or 0) + 1
    h.t = os.time()
    history[a.id] = h
    pcall(sys.call, "files.write", "history.json", history)
    fact.shown = false
    shown_changed(false)
end)

-- The compositor's token for what opens (xdg-activation, made with the
-- press or key that asked), so its window takes the focus; "" without one.
local function token()
    local ok, t = pcall(sys.ask, "apps.token")
    if ok and type(t) == "string" and not string.find(t, "%s") then
        return t
    end
    return ""
end

local function close()
    fact.shown = false
    shown_changed(false)
end

on("open_file", function(i)
    ask("open", fround, i, token())
    close()
end)

on("reveal_file", function(i)
    ask("reveal", fround, i, token())
    close()
end)

on("copy_file", function(i)
    ask("copy", fround, i)
    close()
end)

-- Tab on a path: the chosen one into the field, the cursor after it.
on("complete_file", function(i)
    local c = fcomplete[i + 1]
    if c and c ~= "" then
        text.query = c
        filter()
        emit("completed")
    end
end)

-- Closed: the field is empty again for the next time. (The surface needs
-- no care: scaena takes a closed layer surface off the screen by itself.)
-- A rule's change is heard here; the logic's own is passed by hand.
function shown_changed(open)
    if not open then
        text.query = ""
        -- What was found goes with the words: opened again, nothing of the
        -- last time can be pressed before the new rows come.
        model.found = {}
        model.phits = {}
        presults = {}
        fround = 0
        fcomplete = {}
    else
        -- Folders the index cannot watch are looked at again (now and then).
        ask("shown")
    end
    filter()
end
on("fact:shown", shown_changed)
