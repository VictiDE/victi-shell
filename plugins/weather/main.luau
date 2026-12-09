-- Weather: the forecast from Open-Meteo for the place named in the options.
-- Nothing is asked of the network until a place is written; its position is
-- looked up once (and kept in the store), the forecast every `interval`
-- minutes. The indicator, the popup and the widget are data: the look
-- draws them.

local kit = victi.kit

-- WMO weather codes (Open-Meteo's `weather_code`): words and an icon.
local SKY = {
    [0] = { "Clear", "sun" },
    [1] = { "Mainly clear", "cloud-sun" },
    [2] = { "Partly cloudy", "cloud-sun" },
    [3] = { "Overcast", "cloud" },
    [45] = { "Fog", "cloud-fog" },
    [48] = { "Rime fog", "cloud-fog" },
    [51] = { "Light drizzle", "cloud-rain" },
    [53] = { "Drizzle", "cloud-rain" },
    [55] = { "Heavy drizzle", "cloud-rain" },
    [56] = { "Freezing drizzle", "cloud-rain" },
    [57] = { "Freezing drizzle", "cloud-rain" },
    [61] = { "Light rain", "cloud-rain" },
    [63] = { "Rain", "cloud-rain" },
    [65] = { "Heavy rain", "cloud-rain" },
    [66] = { "Freezing rain", "cloud-rain" },
    [67] = { "Freezing rain", "cloud-rain" },
    [71] = { "Light snow", "cloud-snow" },
    [73] = { "Snow", "cloud-snow" },
    [75] = { "Heavy snow", "cloud-snow" },
    [77] = { "Snow grains", "snowflake" },
    [80] = { "Showers", "cloud-rain" },
    [81] = { "Showers", "cloud-rain" },
    [82] = { "Violent showers", "cloud-rain" },
    [85] = { "Snow showers", "cloud-snow" },
    [86] = { "Snow showers", "cloud-snow" },
    [95] = { "Thunderstorm", "cloud-lightning" },
    [96] = { "Thunderstorm, hail", "cloud-lightning" },
    [99] = { "Thunderstorm, hail", "cloud-lightning" },
}

local function sky(code)
    return SKY[code or -1] or { "Unknown", "cloud" }
end

local function urlencode(s)
    return (string.gsub(s, "[^%w%-%._~]", function(c)
        return string.format("%%%02X", string.byte(c))
    end))
end

local state = {
    place = nil, -- { name, country, lat, lon }
    now = nil, -- the last forecast, decoded
    error = nil,
    asking = false,
    updated = 0,
}
local timer = nil

local function opt(k, default)
    local v = victi.options[k]
    if v == nil then
        return default
    end
    return v
end

local function units()
    if opt("units", "metric") == "imperial" then
        return "fahrenheit", "mph", "°F"
    end
    return "celsius", "kmh", "°C"
end

local function degrees(t)
    if t == nil then
        return "–"
    end
    return string.format("%d°", math.floor(t + 0.5))
end

-- ── what is shown ─────────────────────────────────────────────

local function draw()
    local place = state.place
    local now = state.now
    if opt("place", "") == "" then
        victi.indicator(nil)
        local off = {
            kit.icon({ name = "cloud-sun", label = "No place yet", tone = "muted" }),
            kit.text({ text = "Write a place in Settings, Plugins, Weather. Until then nothing is asked of the internet.", style = "secondary" }),
        }
        victi.popup(off)
        victi.widget(off)
        return
    end
    if now == nil or now.current == nil then
        local words = state.error or (if state.asking then "Asking Open-Meteo…" else "No forecast yet")
        if opt("in_bar", true) then
            victi.indicator({ icon = "cloud", text = "", tooltip = words, state = if state.error then "warning" else "busy" })
        else
            victi.indicator(nil)
        end
        local wait = {
            kit.icon({ name = if state.error then "warning" else "cloud", label = words, tone = if state.error then "warning" else "muted" }),
            kit.buttons({ kit.button({ id = "refresh", label = "Try again", icon = "arrows-clockwise" }) }),
        }
        victi.popup(wait)
        victi.widget(wait)
        return
    end
    local c = now.current
    local s = sky(c.weather_code)
    local _, wind_unit = units()
    local where = place and place.name or opt("place", "")
    local temp = degrees(c.temperature_2m)
    if opt("in_bar", true) then
        victi.indicator({
            icon = s[2],
            text = temp,
            tooltip = string.format("%s: %s, %s", where, string.lower(s[1]), temp),
            menu = { { id = "refresh", label = "Refresh now" } },
        })
    else
        victi.indicator(nil)
    end

    -- The next days, and today's hours as a line.
    local days = {}
    local d = now.daily or {}
    for i = 2, math.min(#(d.time or {}), 4) do
        local ds = sky((d.weather_code or {})[i])
        days[#days + 1] = kit.row({
            icon = ds[2],
            label = victi.date("%A", (d.time_unix or {})[i] or victi.now() + 86400 * (i - 1)),
            sub = ds[1],
            value = string.format("%s / %s", degrees((d.temperature_2m_max or {})[i]), degrees((d.temperature_2m_min or {})[i])),
        })
    end
    local hourly = (now.hourly or {}).temperature_2m or {}
    local points = {}
    local lo, hi = math.huge, -math.huge
    for i = 1, math.min(#hourly, 24) do
        lo = math.min(lo, hourly[i])
        hi = math.max(hi, hourly[i])
    end
    local span = math.max(hi - lo, 1)
    local n = math.min(#hourly, 24)
    for i = 1, n do
        points[#points + 1] = (i - 1) / math.max(n - 1, 1)
        points[#points + 1] = 0.9 - 0.8 * (hourly[i] - lo) / span
    end

    local popup = {
        kit.stat({ icon = s[2], value = temp, label = string.format("%s · %s", s[1], where) }),
        kit.card({
            kit.row({ icon = "thermometer", label = "Feels like", value = degrees(c.apparent_temperature) }),
            kit.row({ icon = "wind", label = "Wind", value = string.format("%d %s", math.floor((c.wind_speed_10m or 0) + 0.5), wind_unit == "mph" and "mph" or "km/h") }),
            kit.row({ icon = "drop", label = "Humidity", value = string.format("%d %%", math.floor((c.relative_humidity_2m or 0) + 0.5)) }),
        }),
    }
    if #points >= 4 then
        popup[#popup + 1] = kit.heading({ text = "Next 24 hours" })
        popup[#popup + 1] = kit.canvas({
            height = 56,
            items = {
                { kind = "area", points = points, tone = "accent" },
                { kind = "line", points = points, tone = "accent", width = 1.5 },
                { kind = "text", x = 0.06, y = 0.12, text = degrees(hi), tone = "secondary" },
                { kind = "text", x = 0.06, y = 0.88, text = degrees(lo), tone = "secondary" },
            },
        })
    end
    if #days > 0 then
        popup[#popup + 1] = kit.card(days)
    end
    popup[#popup + 1] = kit.text({
        text = string.format("Open-Meteo · updated %s", victi.date("%H:%M", state.updated)),
        style = "caption",
    })
    popup[#popup + 1] = kit.buttons({ kit.button({ id = "refresh", label = "Refresh", icon = "arrows-clockwise" }) })
    victi.popup(popup)

    local widget = {
        kit.stat({ icon = s[2], value = temp, label = s[1] }),
        kit.text({ text = where, style = "caption" }),
    }
    if #days > 0 then
        widget[#widget + 1] = days[1]
    end
    victi.widget(widget)
end

-- ── asking Open-Meteo ─────────────────────────────────────────

local forecast

local function failed(why)
    state.asking = false
    state.error = why
    draw()
end

local function locate(name, then_)
    local saved = victi.store.get("place")
    if type(saved) == "table" and saved.query == name then
        state.place = saved
        then_()
        return
    end
    state.asking = true
    draw()
    victi.http.request(
        "https://geocoding-api.open-meteo.com/v1/search?count=1&format=json&name=" .. urlencode(name),
        function(r)
            if not r.ok then
                failed("Cannot reach Open-Meteo: " .. (r.error or "?"))
                return
            end
            local ok, v = pcall(victi.json.decode, r.body)
            local hit = ok and type(v) == "table" and v.results and v.results[1]
            if not hit then
                failed(string.format("No place called \"%s\"", name))
                return
            end
            local p = {
                query = name,
                name = hit.name or name,
                country = hit.country or "",
                lat = hit.latitude,
                lon = hit.longitude,
            }
            victi.store.set("place", p)
            state.place = p
            then_()
        end
    )
end

function forecast()
    local name = opt("place", "")
    if name == "" then
        state.now, state.place, state.error = nil, nil, nil
        draw()
        return
    end
    locate(name, function()
        local p = state.place
        local temp_unit, wind_unit = units()
        local url = string.format(
            "https://api.open-meteo.com/v1/forecast?latitude=%.4f&longitude=%.4f"
                .. "&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m"
                .. "&hourly=temperature_2m&forecast_hours=24"
                .. "&daily=weather_code,temperature_2m_max,temperature_2m_min&forecast_days=4"
                .. "&timezone=auto&timeformat=unixtime&temperature_unit=%s&wind_speed_unit=%s",
            p.lat,
            p.lon,
            temp_unit,
            wind_unit
        )
        state.asking = true
        victi.http.request(url, function(r)
            state.asking = false
            if not r.ok then
                failed("Cannot reach Open-Meteo: " .. (r.error or "?"))
                return
            end
            local ok, v = pcall(victi.json.decode, r.body)
            if not ok or type(v) ~= "table" or v.current == nil then
                failed("Open-Meteo's answer could not be read")
                return
            end
            if v.daily and v.daily.time then
                v.daily.time_unix = v.daily.time
            end
            state.now = v
            state.error = nil
            state.updated = victi.now()
            draw()
        end)
    end)
end

local function schedule()
    if timer then
        victi.cancel(timer)
    end
    timer = victi.every(opt("interval", 30) * 60, forecast)
end

-- ── what the person does ──────────────────────────────────────

victi.on("action", function(id)
    if id == "refresh" then
        forecast()
    end
end)

victi.on("menu", function(id)
    if id == "refresh" then
        forecast()
    end
end)

victi.on("options", function()
    state.now = nil
    schedule()
    forecast()
end)

draw()
schedule()
forecast()
