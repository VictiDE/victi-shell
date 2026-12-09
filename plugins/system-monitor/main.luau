-- System monitor: the processor's and memory's use, measured by VictiDE's
-- host (`read = ["load"]`), kept for the graphs. It measures only while its
-- popup or a widget of it is seen, every `every` seconds; with the bar's
-- indicator alone, once a minute; with nothing shown, not at all.

local kit = victi.kit

local cpu, mem = {}, {} -- the history, oldest first, 0 to 1
local last = nil -- the last measure
local seen = 0 -- popups and widgets open now
local timer = nil
local rate = 0 -- seconds between measures now (0: none)

local function opt(k, default)
    local v = victi.options[k]
    if v == nil then
        return default
    end
    return v
end

local function keep()
    local minutes = tonumber(opt("history", "2")) or 2
    return math.clamp(math.floor(minutes * 60 / opt("every", 2)), 8, 128)
end

local function push(list, v)
    list[#list + 1] = v
    local n = keep()
    while #list > n do
        table.remove(list, 1)
    end
end

-- The graph across the whole width from the first measure: the time
-- before it is drawn at the first measure's height, so it never starts as a
-- stub on the right that grows leftwards.
local function points(list)
    local out = {}
    local n = keep()
    local start = n - #list
    if #list > 0 and start > 0 then
        out[1] = 0
        out[2] = 1 - math.clamp(list[1], 0, 1) * 0.92
    end
    for i, v in ipairs(list) do
        out[#out + 1] = (start + i - 1) / math.max(n - 1, 1)
        out[#out + 1] = 1 - math.clamp(v, 0, 1) * 0.92
    end
    return out
end

local function pct(v)
    return string.format("%d %%", math.floor(math.clamp(v or 0, 0, 1) * 100 + 0.5))
end

local function gib(bytes)
    return string.format("%.1f GiB", (bytes or 0) / 1073741824)
end

local function hottest(l)
    local t = nil
    for _, s in ipairs(l.temperatures or {}) do
        if t == nil or s.celsius > t then
            t = s.celsius
        end
    end
    return t
end

local function draw()
    local l = last
    if opt("in_bar", false) and l ~= nil then
        victi.indicator({
            icon = "cpu",
            text = pct(l.cpu),
            tooltip = string.format("Processor %s · memory %s", pct(l.cpu), pct(l.memory.used / math.max(l.memory.total, 1))),
            state = if l.cpu > 0.9 then "warning" else "normal",
        })
    else
        victi.indicator(nil)
    end
    if l == nil then
        local wait = { kit.icon({ name = "cpu", label = "Measuring…", tone = "muted" }) }
        victi.popup(wait)
        victi.widget(wait)
        return
    end
    local m = l.memory.used / math.max(l.memory.total, 1)
    local graph = {}
    if #cpu >= 2 then
        graph = {
            { kind = "rect", x = 0, y = 0.54, w = 1, h = 0.004, tone = "muted" },
            { kind = "area", points = points(cpu), tone = "accent" },
            { kind = "line", points = points(cpu), tone = "accent", width = 1.5 },
            { kind = "line", points = points(mem), tone = "accent2", width = 1.5 },
        }
    end
    local t = hottest(l)
    local rows = {
        kit.row({ icon = "cpu", label = "Processor", sub = string.format("%d cores", l.cores or 1), value = pct(l.cpu), tone = if l.cpu > 0.9 then "warning" else "normal" }),
        kit.row({ icon = "memory", label = "Memory", sub = string.format("%s of %s", gib(l.memory.used), gib(l.memory.total)), value = pct(m) }),
    }
    if l.disk and l.disk.total and l.disk.total > 0 then
        rows[#rows + 1] = kit.row({ icon = "hard-drive", label = "Home", sub = string.format("%s of %s", gib(l.disk.used), gib(l.disk.total)), value = pct(l.disk.used / l.disk.total) })
    end
    if t ~= nil then
        rows[#rows + 1] = kit.row({ icon = "thermometer", label = "Warmest sensor", value = string.format("%d °C", math.floor(t + 0.5)), tone = if t >= 85 then "danger" elseif t >= 75 then "warning" else "normal" })
    end
    if l.average and l.average[1] then
        rows[#rows + 1] = kit.row({ icon = "gauge", label = "Load", value = string.format("%.2f  %.2f  %.2f", l.average[1], l.average[2] or 0, l.average[3] or 0) })
    end
    local popup = {
        kit.heading({ text = "Processor and memory" }),
        kit.canvas({ height = 96, items = graph }),
        kit.card(rows),
        kit.text({ text = string.format("Every %d s while shown", opt("every", 2)), style = "caption" }),
    }
    victi.popup(popup)
    victi.widget({
        kit.canvas({ height = 72, items = graph }),
        kit.row({ icon = "cpu", label = "Processor", value = pct(l.cpu) }),
        kit.row({ icon = "memory", label = "Memory", value = pct(m) }),
    })
end

local function measure()
    victi.system.get("load", function(l)
        if type(l) ~= "table" or l.error then
            victi.log("load:", l and l.error or "nothing")
            return
        end
        last = l
        push(cpu, l.cpu or 0)
        push(mem, (l.memory.used or 0) / math.max(l.memory.total or 1, 1))
        draw()
    end)
end

-- How often to measure: while seen, `every`; for the bar alone, a minute;
-- else never.
local function pace()
    local want = 0
    if seen > 0 then
        want = opt("every", 2)
    elseif opt("in_bar", false) then
        want = 60
    end
    if want == rate then
        return
    end
    rate = want
    if timer then
        victi.cancel(timer)
        timer = nil
    end
    if want > 0 then
        measure()
        timer = victi.every(want, measure)
    end
end

victi.on("open", function()
    seen += 1
    pace()
end)
victi.on("close", function()
    seen = math.max(seen - 1, 0)
    pace()
end)
victi.on("options", function()
    cpu, mem = {}, {}
    rate = -1
    pace()
    draw()
end)

draw()
pace()
