-- The clock and the calendar (as VictiDE's bar has them).
--
-- The time is written with the strftime format of [bar.clock] (the live text
-- `clock.format`), by a small formatter of our own: os.date in the sandbox
-- does not take every flag victi-config allows (`%-d`), so each conversion
-- is built from os.date("*t") here. It is written again at the start of
-- every minute, or every second when the format shows seconds.

local WEEKDAYS = { "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday" }
local MONTHS = { "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December" }

local function pad(n, width, flag)
    local s = tostring(n)
    if flag == "-" then
        return s
    end
    local fill = (flag == "_") and " " or "0"
    while #s < width do
        s = fill .. s
    end
    return s
end

local function leap(y)
    return (y % 4 == 0 and y % 100 ~= 0) or y % 400 == 0
end

local function days_in(y, m)
    local d = { 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31 }
    if m == 2 and leap(y) then
        return 29
    end
    return d[m]
end

-- 1 Sunday … 7 Saturday, for any date (Sakamoto).
local function weekday(y, m, d)
    local t = { 0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4 }
    if m < 3 then
        y -= 1
    end
    return (y + y // 4 - y // 100 + y // 400 + t[m] + d) % 7 + 1
end

local function day_of_year(t)
    local n = t.day
    for m = 1, t.month - 1 do
        n += days_in(t.year, m)
    end
    return n
end

-- strftime, for the conversions victi-config accepts.
local function format(fmt, t)
    local out = {}
    local i = 1
    while i <= #fmt do
        local c = fmt:sub(i, i)
        if c ~= "%" then
            out[#out + 1] = c
            i += 1
        else
            local flag = nil
            local k = fmt:sub(i + 1, i + 1)
            if k ~= "" and string.find("-_0^#:", k, 1, true) then
                flag = k
                i += 1
                k = fmt:sub(i + 1, i + 1)
            end
            i += 2
            local hour12 = (t.hour % 12 == 0) and 12 or t.hour % 12
            local wday0 = t.wday - 1
            local v
            if k == "H" then v = pad(t.hour, 2, flag)
            elseif k == "k" then v = pad(t.hour, 2, flag or "_")
            elseif k == "I" then v = pad(hour12, 2, flag)
            elseif k == "l" then v = pad(hour12, 2, flag or "_")
            elseif k == "M" then v = pad(t.min, 2, flag)
            elseif k == "S" then v = pad(t.sec, 2, flag)
            elseif k == "p" then v = (t.hour < 12) and "AM" or "PM"
            elseif k == "P" then v = (t.hour < 12) and "am" or "pm"
            elseif k == "a" then v = WEEKDAYS[t.wday]:sub(1, 3)
            elseif k == "A" then v = WEEKDAYS[t.wday]
            elseif k == "b" or k == "h" then v = MONTHS[t.month]:sub(1, 3)
            elseif k == "B" then v = MONTHS[t.month]
            elseif k == "d" then v = pad(t.day, 2, flag)
            elseif k == "e" then v = pad(t.day, 2, flag or "_")
            elseif k == "m" then v = pad(t.month, 2, flag)
            elseif k == "y" then v = pad(t.year % 100, 2, flag)
            elseif k == "Y" then v = tostring(t.year)
            elseif k == "C" then v = pad(t.year // 100, 2, flag)
            elseif k == "j" then v = pad(day_of_year(t), 3, flag)
            elseif k == "u" then v = tostring((wday0 == 0) and 7 or wday0)
            elseif k == "w" then v = tostring(wday0)
            elseif k == "D" then v = pad(t.month, 2) .. "/" .. pad(t.day, 2) .. "/" .. pad(t.year % 100, 2)
            elseif k == "F" then v = t.year .. "-" .. pad(t.month, 2) .. "-" .. pad(t.day, 2)
            elseif k == "R" then v = pad(t.hour, 2) .. ":" .. pad(t.min, 2)
            elseif k == "T" then v = pad(t.hour, 2) .. ":" .. pad(t.min, 2) .. ":" .. pad(t.sec, 2)
            elseif k == "r" then v = pad(hour12, 2) .. ":" .. pad(t.min, 2) .. ":" .. pad(t.sec, 2) .. " " .. ((t.hour < 12) and "AM" or "PM")
            elseif k == "n" then v = " "
            elseif k == "t" then v = " "
            elseif k == "%" then v = "%"
            else
                -- Anything else (%c %x %X %Z %z %U %W %V %G %g …): as the system writes it.
                local ok, s = pcall(os.date, "%" .. k)
                v = ok and s or ""
            end
            if flag == "^" then
                v = v:upper()
            end
            out[#out + 1] = v
        end
    end
    return table.concat(out)
end

return function(shell)
    shell.format_time = format

    local timer = nil
    local function show()
        local now = os.date("*t")
        local fmt = text["clock.format"]
        if fmt == nil or fmt == "" then
            fmt = "%H:%M"
        end
        -- Planum's option: the seconds after the minutes, where the
        -- format has none of its own.
        if fact["opt.clock_seconds"] and string.find(fmt, "%%[-_0^#]?[STrsc]") == nil then
            fmt = string.gsub(fmt, "(%%[-_0^#]?M)", "%1:%%S", 1)
        end
        -- Only what changed is said: each text said wakes the scene's
        -- render, and the date changes once a day.
        local function say(name, value)
            if text[name] ~= value then
                text[name] = value
            end
        end
        say("clock_text", format(fmt, now))
        say("date_text", format("%a %-d %b", now))
        say("cal.today", format("%A, %-d %B %Y", now))
        return now, fmt
    end

    local function schedule()
        local now, fmt = show()
        local seconds = string.find(fmt, "%%[-_0^#]?[STrsc]") ~= nil
        -- A little past the minute, so the new minute is the one that is read.
        local wait = seconds and 1000 or ((60 - now.sec) * 1000 + 50)
        if timer then
            cancel(timer)
        end
        timer = after(math.max(math.floor(wait), 50), schedule)
    end
    schedule()
    on("text:clock.format", schedule)
    on("fact:opt.clock_seconds", schedule)

    -- ── the calendar ─────────────────────────────────────────────
    local shown = nil -- { year, month } of the month the popup shows

    local function fill()
        local today = os.date("*t")
        if shown == nil then
            shown = { year = today.year, month = today.month }
        end
        local y, m = shown.year, shown.month
        text["cal.title"] = MONTHS[m] .. " " .. y
        -- Monday first: how many days of the month before show on the first row.
        local lead = (weekday(y, m, 1) + 5) % 7
        local py, pm = y, m - 1
        if pm < 1 then
            py, pm = y - 1, 12
        end
        local ny, nm = y, m + 1
        if nm > 12 then
            ny, nm = y + 1, 1
        end
        local before = days_in(py, pm)
        local count = days_in(y, m)
        local days = {}
        for k = 0, 41 do
            local n, out, yy, mm
            if k < lead then
                n, out, yy, mm = before - lead + k + 1, true, py, pm
            elseif k < lead + count then
                n, out, yy, mm = k - lead + 1, false, y, m
            else
                n, out, yy, mm = k - lead - count + 1, true, ny, nm
            end
            days[#days + 1] = { n = n, out = out, today = (yy == today.year and mm == today.month and n == today.day) }
        end
        model.days = days
        for d = 0, 6 do
            -- Monday is 2 in os.date's count.
            text["cal.wd." .. d] = WEEKDAYS[(d + 1) % 7 + 1]:sub(1, 2)
        end
    end

    on("cal_step", function(step)
        if shown == nil then
            fill()
        end
        local m = shown.month + (step or 0)
        local y = shown.year
        while m < 1 do
            m += 12
            y -= 1
        end
        while m > 12 do
            m -= 12
            y += 1
        end
        shown = { year = y, month = m }
        fill()
    end)

    function shell.cal_reset()
        shown = nil
        fill()
    end
    on("cal_reset", shell.cal_reset)

    fill()
end
