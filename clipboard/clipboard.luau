-- The clipboard history's logic: the list as the supervisor tells it, the
-- filter typed into it, and the requests back (`clip.req`, "SEQ WORDS…").

local seq = 0
local function request(...)
    seq += 1
    local words = { tostring(seq) }
    for _, w in ipairs({ ... }) do
        words[#words + 1] = tostring(w)
    end
    text["clip.req"] = table.concat(words, " ")
end

local all = {} -- the history, newest first, as the supervisor said it
local shown_rows = {} -- what the model shows now (all, or what matches)

local function ago(t)
    local s = os.time() - (t or os.time())
    if s < 45 then
        return "now"
    elseif s < 3600 then
        return tostring(math.max(1, (s + 30) // 60)) .. " min ago"
    elseif s < 86400 then
        return tostring(s // 3600) .. " h ago"
    end
    return os.date("%d %b", t)
end

local function matches(e, words)
    local hay = string.lower((e.text or "") .. " " .. (e.detail or "") .. (e.kind == "picture" and " picture image" or ""))
    for _, w in ipairs(words) do
        if not string.find(hay, w, 1, true) then
            return false
        end
    end
    return true
end

local function refresh()
    local q = string.lower(text.query or "")
    local words = {}
    for w in string.gmatch(q, "%S+") do
        words[#words + 1] = w
    end
    local rows = {}
    for _, e in ipairs(all) do
        if #words == 0 or matches(e, words) then
            rows[#rows + 1] = {
                id = e.id,
                picture = e.kind == "picture",
                line = e.kind == "picture" and "Picture" or (e.line ~= "" and e.line or e.text),
                detail = e.detail or "",
                when = ago(e.when),
                thumb = e.thumb or "",
            }
        end
        if #rows >= 40 then
            break
        end
    end
    shown_rows = rows
    model.clips = rows
    fact.matched = #rows
    fact.searching = #words > 0
    if fact.sel >= #rows then
        fact.sel = math.max(#rows - 1, 0)
    end
end

on("text:clip.list", function(list)
    all = json.decode(list) or {}
    refresh()
end)

-- Times say "2 min ago": kept true while it is open, by a timer that runs
-- only then (closed, nothing wakes the logic).
local aging = nil

local function stop_aging()
    if aging then
        cancel(aging)
        aging = nil
    end
end

local function open()
    if not fact.shown then
        text["clip.where"] = text["out.primary"]
    end
    text.query = ""
    fact.sel = 0
    refresh()
    fact.shown = true
    if not aging then
        aging = every(30000, refresh)
    end
end

local function close()
    fact.shown = false
    stop_aging()
end

-- Closed by the scene's own rule (Escape).
on("fact:shown", function(v)
    if not v then
        stop_aging()
    end
end)

on("toggle", function()
    if fact.shown then
        close()
    else
        open()
    end
end)
on("open", open)
on("close", close)

on("choose", function(i)
    local r = shown_rows[(i or 0) + 1]
    if r == nil then
        return
    end
    request("pick", r.id)
    close()
end)

on("remove", function(i)
    local r = shown_rows[(i or 0) + 1]
    if r == nil then
        return
    end
    request("remove", r.id)
end)

on("clear_all", function()
    request("clear")
end)

-- Typing: printable letters go into the filter, Backspace takes one back.
on("key", function(name, typed)
    if not fact.shown then
        return
    end
    if name == "BackSpace" then
        local q = text.query or ""
        local last = utf8.offset(q, -1)
        if last then
            text.query = string.sub(q, 1, last - 1)
            fact.sel = 0
            refresh()
        end
        return
    end
    if typed ~= nil and typed ~= "" and not string.find(typed, "%c") then
        text.query = (text.query or "") .. typed
        fact.sel = 0
        refresh()
    end
end)

