-- Clipboard history: VictiDE's own history of copied text (the shell keeps
-- it; this plugin only reads it while its popup is open or a search asks),
-- searched from the launcher and listed in a popup. Choosing an entry puts
-- it back on the clipboard. Nothing is kept by the plugin itself.

local kit = victi.kit

local entries = {} -- the history as last read: { id, text, when }
local why_not = nil -- why the history cannot be read (off, locked)

local function opt(k, default)
    local v = victi.options[k]
    if v == nil then
        return default
    end
    return v
end

-- One line of an entry, for a row.
local function line(text)
    local s = string.gsub(text, "%s+", " ")
    s = string.gsub(s, "^ ", "")
    if utf8.len(s) and utf8.len(s) > 80 then
        s = string.sub(s, 1, utf8.offset(s, 80) - 1) .. "…"
    end
    return s
end

local function ago(t)
    local s = victi.now() - (t or 0)
    if s < 60 then
        return "now"
    elseif s < 3600 then
        return string.format("%d min", s // 60)
    elseif s < 86400 then
        return string.format("%d h", s // 3600)
    end
    return victi.date("%d %b", t)
end

local function draw()
    if why_not then
        victi.popup({
            kit.icon({ name = "clipboard-text", label = why_not, tone = "muted" }),
        })
        return
    end
    local items = {}
    for i, e in ipairs(entries) do
        if i > math.min(opt("shown", 12), 30) then
            break
        end
        items[#items + 1] = { id = tostring(e.id), title = line(e.text), value = ago(e.when) }
    end
    if #items == 0 then
        victi.popup({ kit.icon({ name = "clipboard-text", label = "Nothing copied yet", tone = "muted" }) })
        return
    end
    victi.popup({
        kit.list({ id = "entry", items = items }),
        kit.text({ text = "Choosing one copies it again.", style = "caption" }),
    })
end

local function read(then_)
    victi.clipboard.history(function(list)
        if type(list) == "table" and list.error then
            why_not = "The history cannot be read: " .. tostring(list.error)
            entries = {}
        else
            why_not = nil
            entries = list or {}
        end
        if then_ then
            then_()
        end
    end)
end

victi.indicator({ icon = "clipboard-text", tooltip = "Clipboard history" })

victi.on("open", function(what)
    if what == "popup" then
        read(draw)
    end
end)

victi.on("close", function(what)
    if what == "popup" then
        -- Nothing of the history is kept while nothing shows it.
        entries = {}
        victi.popup({})
    end
end)

victi.on("action", function(id, value)
    if id == "entry" and value ~= nil then
        victi.clipboard.restore(tonumber(value) or 0)
    end
end)

-- Search: the history is read when a search needs it (again after 5 s,
-- as it moves on), and each query is answered through `reply` once it is:
-- the words typed while it is read are answered when it comes, with what
-- matches them, never the words before.
local searched = {}
local reading = false
local last_read = -1000
local waiting = nil -- the newest query asked while the history is read

local function matches(words)
    local out = {}
    for _, e in ipairs(searched) do
        local t = string.lower(e.text or "")
        local all = true
        for w in string.gmatch(words, "%S+") do
            if not string.find(t, w, 1, true) then
                all = false
                break
            end
        end
        if all then
            out[#out + 1] = { id = tostring(e.id), title = line(e.text), subtitle = "Copied " .. ago(e.when) .. " · Enter copies it again", icon = "clipboard-text" }
            if #out >= 8 then
                break
            end
        end
    end
    return out
end

victi.search(function(query, reply)
    local q = string.lower(query)
    local words = string.match(q, "^clip%s+(.*)$")
    if words == nil then
        if not opt("everywhere", false) then
            reply({})
            return
        end
        words = q
    end
    if victi.now() - last_read <= 5 then
        reply(matches(words))
        return
    end
    waiting = { words = words, reply = reply }
    if reading then
        return
    end
    reading = true
    read(function()
        reading = false
        last_read = victi.now()
        searched = entries
        entries = {}
        local w = waiting
        waiting = nil
        if w then
            w.reply(matches(w.words))
        end
    end)
end)

victi.on("result", function(id)
    victi.clipboard.restore(tonumber(id) or 0)
end)
