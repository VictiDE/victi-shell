-- The indicators and their cards.
--
-- The indicators are a list (`inds`), written again whenever one of them
-- changes: the keyboard layout (while there is more than one), the
-- notifications' bell, Bluetooth, the network, the volume, the battery
-- (or, on a machine with none, the power mode), and the pending updates,
-- the night light and the screen being shared when the shell says so.
-- `shell.indicators` is the list's order; another piece adds one with
-- `shell.add_indicator(entry)` (a record as `inds` takes it, with `press`,
-- `middle`, `scroll` functions of its own).
--
-- Each card is rows of data (logic/cards.luau): the volume (the device's
-- level, the other devices to play on, the microphone, each program that
-- plays), the network (Wi-Fi, the networks in reach, airplane mode, and
-- Settings for the rest), Bluetooth (the paired devices), the battery and
-- the power mode, the keyboard layout. Nothing here draws.

local PROFILES = { "power-saver", "balanced", "performance" }
local PROFILE_NAMES = { "Power saver", "Balanced", "Performance" }
local KINDS = {
    headphones = 1, headset = 1, speaker = 2, keyboard = 3, mouse = 4,
    gamepad = 5, phone = 6, computer = 7, watch = 8,
}
local NET_ERRORS = {
    password = "No password was given, or it was wrong",
    timeout = "The network did not answer in time",
    gone = "The network or the device went away",
    unauthorized = "Not allowed (the administrator's password was not given)",
    unsupported = "This kind of network cannot be joined from here: use Settings",
    busy = "Busy: try again in a moment",
    failed = "It did not work",
}

local function pct(v)
    return tostring(math.floor((v or 0) * 100 + 0.5)) .. " %"
end

return function(shell)
    local audio, net, bt, bat, pp = nil, nil, nil, nil, nil
    local extra = {}
    local plugged = {} -- the plugins' indicators (`text plugins.bar`)
    local list = {}
    local scanning = false
    -- Where an indicator was last pressed (`ind_at`, before its press).
    local pressed_x = -1

    -- ── the list ─────────────────────────────────────────────────
    local function build()
        local out = {}
        -- A plugin sees the screen (its live window thumbnails): the
        -- shell's list of them, each with Stop, at the panel's edge where
        -- a plugin's popup opens (`ind_at`, below). First, so that the
        -- list's cap never leaves it out.
        if fact["sampling.on"] then
            out[#out + 1] = {
                key = "sampling", kind = 14, label = text["sampling.glyph"] or "",
                tip = "Seeing your screen: " .. (text["sampling.who"] or ""),
                press = function()
                    shell.request("plugin", "pop", "screen_sampling", pressed_x)
                end,
            }
        end
        if fact["kbd.many"] then
            local label = text["kbd.label"] or ""
            out[#out + 1] = { key = "kbd", kind = 1, label = label ~= "" and string.upper(string.sub(label, 1, 3)) or "?",
                              tip = "Keyboard layout: " .. ((text["kbd.name"] or "") ~= "" and text["kbd.name"] or label) }
        end
        for _, e in ipairs(extra) do
            out[#out + 1] = e
        end
        for _, e in ipairs(plugged) do
            out[#out + 1] = e
        end
        if fact["capture.active"] then
            out[#out + 1] = { key = "capture", kind = 12, tip = "The screen is being shared or recorded" }
        end
        if fact["upd.shown"] then
            local n = fact["upd.count"] or 0
            out[#out + 1] = { key = "upd", kind = 10, tip = n .. (if n == 1 then " update" else " updates") .. " to install" }
        end
        if fact["nl.ok"] then
            out[#out + 1] = { key = "night", kind = 11, on = fact["nl.on"] == true, tip = text["nl.tip"] or "Night light" }
        end
        if fact["notif.enabled"] then
            local n = fact["notif.count"] or 0
            local dnd = fact["notif.dnd"] == true
            out[#out + 1] = { key = "bell", kind = 2, on = dnd, badge = n,
                              tip = (if dnd then "Do not disturb · " else "") .. (if n == 0 then "No notifications" elseif n == 1 then "1 notification" else (n .. " notifications")) }
        end
        if bt and bt.present and bt.running then
            local connected = false
            local names = {}
            for _, d in ipairs(bt.devices or {}) do
                if d.connected then
                    connected = true
                    names[#names + 1] = d.name or d.address
                end
            end
            out[#out + 1] = { key = "bt", kind = 3, on = connected, level = bt.powered and 1 or 0,
                              tip = if not bt.powered then "Bluetooth is off" elseif connected then ("Bluetooth · " .. table.concat(names, ", ")) else "Bluetooth" }
        end
        if net then
            local kind, tip, level = 6, "Offline", 0
            if net.online and net.kind == "wifi" then
                kind, level = 4, net.strength or 0
                tip = "Wi-Fi · " .. ((net.name or "") ~= "" and net.name or "connected") .. " · " .. math.floor(level) .. " %"
            elseif net.online then
                kind = 5
                tip = (if net.kind == "wired" then "Wired" else "Online") .. (((net.name or "") ~= "") and (" · " .. net.name) or "")
            elseif net.airplane then
                tip = "Airplane mode"
            end
            out[#out + 1] = { key = "net", kind = kind, level = level, tip = tip }
        end
        if audio then
            out[#out + 1] = { key = "vol", kind = 7, level = audio.volume or 0, on = not audio.muted,
                              tip = "Volume " .. pct(audio.volume) .. (if audio.muted then " · muted" else "") }
        end
        if bat and bat.present then
            local p = math.floor(bat.percent or 0)
            out[#out + 1] = { key = "pwr", kind = 8, level = p, on = bat.charging == true,
                              tip = "Battery " .. p .. " %" .. (if bat.charging then " · charging" else "") }
        elseif pp and pp.present then
            out[#out + 1] = { key = "pwr", kind = 13, level = pp.active or 1, tip = "Power mode: " .. (PROFILE_NAMES[(pp.active or 1) + 1] or "") }
        end
        -- In the arrangement's order (logic/arrange.luau): the place
        -- `panel_status` names each by its item (a plugin's `plugin:ID`);
        -- what it leaves out is not shown. What another piece adds
        -- (`shell.add_indicator`) comes first, as it did.
        local NAMES = { kbd = "keyboard", capture = "capture", upd = "updates", night = "night_light", bell = "bell", bt = "bluetooth",
                        net = "network", vol = "volume", pwr = "battery" }
        local order = shell.place("panel_status", nil)
        if order ~= nil then
            local by = {}
            local first = {}
            for _, e in ipairs(out) do
                local n = NAMES[e.key] or e.key
                if string.sub(e.key, 1, 7) == "plugin:" or NAMES[e.key] ~= nil then
                    by[n] = e
                else
                    first[#first + 1] = e
                end
            end
            local arranged = first
            local lead = #first
            for _, n in ipairs(order) do
                if by[n] ~= nil then
                    arranged[#arranged + 1] = by[n]
                    by[n] = nil
                end
            end
            -- The screen being shared is never left out (VictiDE keeps it
            -- shown wherever an arrangement would put it), after the
            -- screen-sampling item, whose place the shell is told.
            if by.capture ~= nil then
                table.insert(arranged, lead + 1, by.capture)
            end
            out = arranged
        end
        list = out
        -- The icon theme's symbolic icon for each (freedesktop names, which
        -- the common themes have), drawn in the text colour; the panel's own
        -- glyph is drawn where an entry has none.
        local function symbolic(e)
            local k, lv = e.kind, e.level or 0
            if k == 2 then
                return if e.on then "notifications-disabled-symbolic" else "notifications-symbolic"
            elseif k == 3 then
                return if lv < 0.5 then "bluetooth-disabled-symbolic" else "bluetooth-active-symbolic"
            elseif k == 4 then
                local steps = { "none", "weak", "ok", "good", "excellent" }
                return "network-wireless-signal-" .. steps[math.clamp(math.floor(lv / 25 + 0.5), 0, 4) + 1] .. "-symbolic"
            elseif k == 5 then
                return "network-wired-symbolic"
            elseif k == 6 then
                return "network-offline-symbolic"
            elseif k == 7 then
                if not e.on or lv <= 0 then
                    return "audio-volume-muted-symbolic"
                end
                return "audio-volume-" .. (if lv < 0.34 then "low" elseif lv < 0.67 then "medium" else "high") .. "-symbolic"
            elseif k == 8 then
                local tens = math.clamp(math.floor(lv / 10 + 0.5) * 10, 0, 100)
                return "battery-level-" .. tens .. (if e.on then "-charging" else "") .. "-symbolic"
            elseif k == 10 then
                return "software-update-available-symbolic"
            elseif k == 11 then
                return if e.on then "weather-clear-night-symbolic" else "night-light-disabled-symbolic"
            elseif k == 13 then
                local names = { "power-profile-power-saver-symbolic", "power-profile-balanced-symbolic", "power-profile-performance-symbolic" }
                return names[math.clamp(math.floor(lv), 0, 2) + 1]
            end
            return ""
        end
        local rows = {}
        for i, e in ipairs(out) do
            if i > 12 then
                break
            end
            local sym = symbolic(e)
            rows[i] = { key = e.key, kind = e.kind, label = e.label or "", tip = e.tip or "", level = e.level or 0,
                        on = e.on == true, badge = e.badge or 0, icon = e.icon or "", has_sym = sym ~= "", symi = sym }
        end
        model.inds = rows
    end
    shell.indicators = function()
        return list
    end
    shell.on_arranged(build)
    -- A plugin's indicator by its id (the menu's foot shows one too).
    function shell.plugin_indicator(id)
        for _, e in ipairs(plugged) do
            if e.key == "plugin:" .. id then
                return e
            end
        end
        return nil
    end
    function shell.add_indicator(e)
        extra[#extra + 1] = e
        build()
    end

    -- The plugins' indicators, as the supervisor says them (the same list
    -- VictiDE's bar shows): their text, or their name's first letters, and
    -- a press, a middle press and the wheel told to the plugin. A left
    -- press opens the plugin's popup at the indicator (VictiDE's plugpop/,
    -- in Planum's frame), or is the plugin's when it has none: the
    -- supervisor says which, told where the press was (`ind_at`).
    on("ind_at", function(x)
        pressed_x = math.floor(tonumber(x) or -1)
    end)
    on("text:plugins.bar", function(raw)
        local ok, items = pcall(json.decode, raw or "[]")
        plugged = {}
        if ok and type(items) == "table" then
            for i, it in ipairs(items) do
                if i > 6 then
                    break
                end
                local key = tostring(it.key or "")
                local name = tostring(it.name or key)
                local label = tostring(it.text or "")
                plugged[#plugged + 1] = {
                    key = "plugin:" .. key, kind = 1,
                    label = if label ~= "" then string.sub(label, 1, 6) else string.upper(string.sub(name, 1, 2)),
                    tip = if (it.tip or "") ~= "" then tostring(it.tip) else name,
                    press = function()
                        shell.request("plugin", "pop", key, pressed_x)
                    end,
                    middle = function()
                        shell.request("plugin", "press", key, "middle")
                    end,
                    scroll = function(d)
                        shell.request("plugin", "scroll", key, d)
                    end,
                }
            end
        end
        build()
        if shell.plugins_changed then
            shell.plugins_changed()
        end
    end)

    on("text:sampling.who", build)
    -- Where the screen-sampling item is, for a plugin's popup over the
    -- panel to pass presses on it to the list (plugpop).
    on("samp_at", function()
        shell.request("plugin", "sampling-at", math.round(fact.samp_x or 0), math.round(fact.samp_iy or 0),
            math.round(fact.samp_w or 0), math.round(fact.samp_h or 0))
    end)
    for _, name in ipairs({ "kbd.many", "kbd.caps", "capture.active", "sampling.on", "upd.shown", "upd.count", "nl.ok", "nl.on", "notif.enabled", "notif.count", "notif.dnd" }) do
        on("fact:" .. name, function()
            build()
            shell.refresh_card("kbd")
        end)
    end
    on("text:kbd.label", build)
    on("text:kbd.name", function()
        build()
        shell.refresh_card("kbd")
    end)
    on("text:nl.tip", build)

    sys.watch("audio", function(a)
        audio = a
        build()
        shell.refresh_card("vol")
    end)
    sys.watch("network", function(n)
        net = n
        build()
        shell.refresh_card("net")
    end)
    sys.watch("bluetooth", function(v)
        bt = v
        build()
        shell.refresh_card("bt")
    end)
    sys.watch("battery", function(b)
        bat = b
        build()
        shell.refresh_card("pwr")
    end)
    sys.watch("power", function(v)
        pp = v
        build()
        shell.refresh_card("pwr")
    end)

    local function card_of(key)
        return ({ kbd = "kbd", bt = "bt", net = "net", vol = "vol", pwr = "pwr", upd = "upd" })[key]
    end

    on("ind_press", function(i)
        local e = list[i + 1]
        if e == nil then
            return
        end
        if e.press then
            e.press()
        elseif e.key == "bell" then
            -- Planum's own list of them, where the shell tells it (`text
            -- notif.list`); VictiDE's centre otherwise.
            if text["notif.list"] ~= nil then
                shell.open_card("notes")
            else
                shell.close_pop()
                shell.request("notifications", "centre")
            end
        elseif e.key == "night" then
            shell.request("night", "toggle")
        elseif card_of(e.key) then
            shell.open_card(card_of(e.key))
        end
    end)

    on("ind_middle", function(i)
        local e = list[i + 1]
        if e == nil then
            return
        end
        if e.middle then
            e.middle()
        elseif e.key == "vol" then
            pcall(sys.call, "audio.mute")
        elseif e.key == "kbd" then
            shell.request("wm", "switch-layout", "next")
        end
    end)

    on("ind_scroll", function(v)
        local k = math.floor((v + 5) / 10)
        local d = v - 10 * k
        local e = list[k + 1]
        if e == nil then
            return
        end
        if e.scroll then
            e.scroll(d)
        elseif e.key == "vol" then
            pcall(sys.call, "audio.step", 0.05 * d)
        elseif e.key == "kbd" then
            shell.request("wm", "switch-layout", "next")
        end
    end)

    function shell.indicator_tip(i)
        local e = list[i + 1]
        return e and e.tip or nil
    end

    local function settings(page)
        shell.close_pop()
        shell.request("settings", page)
    end

    -- ── the volume ───────────────────────────────────────────────
    shell.card("vol", {
        width = 340,
        title = "Audio volume",
        rows = function()
            local a = audio
            if a == nil then
                return { { kind = 6, label = "There is no sound server" } }
            end
            local out = {}
            local outputs = a.outputs or {}
            local name = "Volume"
            for _, d in ipairs(outputs) do
                if d.default and (d.name or "") ~= "" then
                    name = d.name
                end
            end
            out[#out + 1] = { kind = 0, label = "Sound out" }
            out[#out + 1] = { kind = 3, glyph = 1, label = name, level = a.volume or 0, on = not a.muted, act = "out" }
            if #outputs > 1 then
                for i, d in ipairs(outputs) do
                    if i <= 5 then
                        out[#out + 1] = { kind = 1, label = d.name or "", chosen = d.default == true, act = "device", id = d.id }
                    end
                end
            end
            local inputs = a.inputs or {}
            if #inputs > 0 then
                local mic = "Microphone"
                for _, d in ipairs(inputs) do
                    if d.default and (d.name or "") ~= "" then
                        mic = d.name
                    end
                end
                out[#out + 1] = { kind = 0, label = "Sound in" }
                out[#out + 1] = { kind = 3, glyph = 2, label = mic, level = a.input or 0, on = not a.input_muted, act = "in" }
            end
            local apps = a.apps or {}
            if #apps > 0 then
                out[#out + 1] = { kind = 0, label = "Applications" }
                for i, p in ipairs(apps) do
                    if i <= 8 then
                        out[#out + 1] = { kind = 3, glyph = if (p.icon or "") ~= "" then 20 else 1, icon = p.icon or "",
                                          label = (p.name or "") ~= "" and p.name or (p.binary or "A program"),
                                          level = p.volume or 0, on = not p.muted, act = "app", id = p.id }
                    end
                end
            end
            return out
        end,
        press = function(r)
            if r.act == "out" then
                pcall(sys.call, "audio.mute")
            elseif r.act == "in" then
                pcall(sys.call, "audio.input_mute")
            elseif r.act == "app" then
                pcall(sys.call, "audio.app_mute", r.id)
            elseif r.act == "device" then
                pcall(sys.call, "audio.default", r.id)
            end
        end,
        set = function(r, v)
            if r.act == "out" then
                pcall(sys.call, "audio.volume", v)
            elseif r.act == "in" then
                pcall(sys.call, "audio.input", v)
            elseif r.act == "app" then
                pcall(sys.call, "audio.app_volume", r.id, v)
            end
        end,
    })

    -- ── the network ──────────────────────────────────────────────
    local function scan(on_)
        if on_ ~= scanning then
            scanning = on_
            pcall(sys.call, "network.scan", on_)
        end
    end

    shell.card("net", {
        width = 320,
        title = "Networks",
        page = "network",
        rows = function()
            local n = net
            if n == nil then
                return { { kind = 6, label = "There is no network service" }, { kind = 5, glyph = 15, label = "Network settings", act = "settings" } }
            end
            local out = {}
            if n.online and n.kind == "wired" then
                out[#out + 1] = { kind = 1, glyph = 4, label = "Wired", detail = n.name or "", chosen = true, act = "none", active = true }
            end
            if n.wifi_device then
                out[#out + 1] = { kind = 2, glyph = 3, level = n.strength or 0, label = "Wi-Fi", on = n.wifi == true and not n.airplane, act = "wifi" }
                if n.wifi and not n.airplane then
                    local any = false
                    for i, x in ipairs(n.networks or {}) do
                        if i > 6 then
                            break
                        end
                        any = true
                        out[#out + 1] = {
                            kind = 1, glyph = 3, level = x.strength or 0, label = x.ssid or "",
                            detail = if x.active then "Connected" elseif x.known then "Saved" elseif x.secure then "Secured" else "Open",
                            chosen = x.active == true, act = "join", ssid = x.ssid,
                        }
                    end
                    if not any then
                        out[#out + 1] = { kind = 6, label = if n.scanning then "Looking for networks…" else "No networks in reach" }
                    end
                end
            end
            out[#out + 1] = { kind = 2, glyph = 10, label = "Airplane mode", on = n.airplane == true, act = "airplane" }
            local e = n.error or "none"
            if NET_ERRORS[e] then
                out[#out + 1] = { kind = 6, label = NET_ERRORS[e] }
            end
            return out
        end,
        press = function(r)
            local n = net or {}
            if r.act == "wifi" then
                pcall(sys.call, "network.wifi", not (n.wifi == true))
            elseif r.act == "airplane" then
                pcall(sys.call, "network.airplane", not (n.airplane == true))
            elseif r.act == "join" and not r.chosen then
                -- A saved network is joined as it was saved; a new secured
                -- one makes the network dialog (the session's agent) ask.
                local ok, err = pcall(sys.call, "network.connect", r.ssid)
                if not ok then
                    log("connect:", err)
                end
            elseif r.act == "settings" then
                settings("network")
            end
        end,
        opened = function()
            scan(true)
        end,
        closed = function()
            scan(false)
        end,
    })

    -- ── the notifications ────────────────────────────────────────
    -- The bell's card, as Plasma's applet: do not disturb and clear all at
    -- its head, the latest notifications (what the notifications' scene
    -- tells, `text notif.list`: newest first, at most eight), or a word
    -- that there are none. A press on one opens VictiDE's centre.
    local function notes()
        local ok, v = pcall(json.decode, text["notif.list"] or "[]")
        if ok and type(v) == "table" then
            return v
        end
        return {}
    end
    shell.card("notes", {
        width = 360,
        title = "Notifications",
        page = "notifications",
        rows = function()
            local list = notes()
            local out = {
                { kind = 2, glyph = 21, label = "Do not disturb", on = fact["notif.dnd"] == true, act = "dnd" },
            }
            if #list == 0 then
                out[#out + 1] = { kind = 4 }
                out[#out + 1] = { kind = 6, label = "No new notifications" }
                return out
            end
            out[#out + 1] = { kind = 1, glyph = 13, label = "Clear all", act = "clear" }
            out[#out + 1] = { kind = 4 }
            for i, n in ipairs(list) do
                if i > 8 then
                    break
                end
                local app = (n.app or "") ~= "" and n.app or "Notification"
                local said = (n.body or "") ~= "" and n.body or app
                local title = (n.title or "") ~= "" and n.title or app
                out[#out + 1] = { kind = 1, glyph = if (n.icon or "") ~= "" then 20 else 0, icon = n.icon or "", label = title,
                                  detail = said .. " · " .. (n.ago or ""), act = "note" }
            end
            return out
        end,
        press = function(r)
            if r.act == "dnd" then
                shell.request("notifications", "dnd")
            elseif r.act == "clear" then
                shell.request("notifications", "clear")
                shell.close_pop()
            elseif r.act == "note" then
                shell.close_pop()
                shell.request("notifications", "centre")
            end
        end,
    })
    on("text:notif.list", function()
        shell.refresh_card("notes")
    end)
    on("fact:notif.dnd", function()
        shell.refresh_card("notes")
    end)

    -- ── Bluetooth ────────────────────────────────────────────────
    shell.card("bt", {
        width = 320,
        title = "Bluetooth",
        page = "bluetooth",
        rows = function()
            local v = bt
            if v == nil then
                return {}
            end
            local out = { { kind = 2, glyph = 5, label = "Bluetooth", on = v.powered == true, act = "power" } }
            if v.powered then
                local paired = {}
                for _, d in ipairs(v.devices or {}) do
                    if d.paired then
                        paired[#paired + 1] = d
                    end
                end
                table.sort(paired, function(a, b)
                    if (a.connected == true) ~= (b.connected == true) then
                        return a.connected == true
                    end
                    return string.lower(a.name or "") < string.lower(b.name or "")
                end)
                for i, d in ipairs(paired) do
                    if i > 6 then
                        break
                    end
                    local detail = if d.connected then "Connected" else "Not connected"
                    if (d.battery or -1) >= 0 then
                        detail = detail .. " · " .. math.floor(d.battery) .. " %"
                    end
                    out[#out + 1] = { kind = 1, glyph = 6, level = KINDS[d.kind or ""] or 0, label = (d.name or "") ~= "" and d.name or d.address,
                                      detail = detail, chosen = d.connected == true, act = "device", address = d.address, connected = d.connected == true }
                end
                if #paired == 0 then
                    out[#out + 1] = { kind = 6, label = "No paired devices: pair one in Settings" }
                end
            end
            if (v.error or "") ~= "" then
                out[#out + 1] = { kind = 6, label = v.error }
            end
            return out
        end,
        press = function(r)
            if r.act == "power" then
                pcall(sys.call, "bluetooth.power", not ((bt or {}).powered == true))
            elseif r.act == "device" then
                pcall(sys.call, if r.connected then "bluetooth.disconnect" else "bluetooth.connect", r.address)
            elseif r.act == "settings" then
                settings("bluetooth")
            end
        end,
    })

    -- ── the battery and the power mode ───────────────────────────
    local function offered(i)
        if pp == nil or not pp.present then
            return false
        end
        if i == 1 then
            return pp.saver == true
        elseif i == 3 then
            return pp.performance == true
        end
        return true
    end

    shell.card("pwr", {
        width = 300,
        title = "Power and battery",
        rows = function()
            local out = {}
            if bat and bat.present then
                local p = math.floor(bat.percent or 0)
                out[#out + 1] = { kind = 0, label = "Battery " .. p .. " %" .. (if bat.charging then " · charging" else "") }
            end
            if pp and pp.present then
                out[#out + 1] = { kind = 0, label = "Power mode" }
                for i = 1, 3 do
                    if offered(i) then
                        out[#out + 1] = { kind = 1, glyph = 8, level = i - 1, label = PROFILE_NAMES[i], chosen = (pp.active or 1) == i - 1, act = "profile", profile = i }
                    end
                end
                if (pp.degraded or "") ~= "" then
                    out[#out + 1] = { kind = 6, label = "Performance is held back (" .. pp.degraded .. ")" }
                end
            elseif #out == 0 then
                out[#out + 1] = { kind = 6, label = "No battery and no power modes on this computer" }
            end
            out[#out + 1] = { kind = 4 }
            out[#out + 1] = { kind = 5, glyph = 15, label = "Power settings", act = "settings" }
            return out
        end,
        press = function(r)
            if r.act == "profile" then
                local ok, e = pcall(sys.call, "power.profile", PROFILES[r.profile])
                if not ok then
                    log("power profile:", e)
                end
            elseif r.act == "settings" then
                settings("power")
            end
        end,
    })

    -- ── the keyboard layout ──────────────────────────────────────
    shell.card("kbd", {
        width = 260,
        title = "Keyboard layout",
        page = "keyboard",
        rows = function()
            local name = text["kbd.name"] or ""
            local out = { { kind = 0, label = name ~= "" and name or (text["kbd.label"] or "Keyboard") } }
            out[#out + 1] = { kind = 1, glyph = 9, label = "Next layout", act = "next" }
            if fact["kbd.caps"] then
                out[#out + 1] = { kind = 6, label = "Caps Lock is on" }
            end
            return out
        end,
        press = function(r)
            if r.act == "next" then
                shell.request("wm", "switch-layout", "next")
            elseif r.act == "settings" then
                settings("keyboard")
            end
        end,
    })

    -- ── the updates ──────────────────────────────────────────────
    shell.card("upd", {
        width = 320,
        title = "Updates",
        rows = function()
            local out = {}
            local ok, l = pcall(json.decode, text["upd.list"] or "[]")
            local n = fact["upd.count"] or 0
            out[1] = { kind = 0, label = n .. (if n == 1 then " update" else " updates") }
            if ok and type(l) == "table" then
                for i, u in ipairs(l) do
                    if i > 8 then
                        break
                    end
                    out[#out + 1] = { kind = 6, label = (u.n or "") .. "  " .. (u.o or "") .. " → " .. (u.v or "") }
                end
            end
            out[#out + 1] = { kind = 4 }
            out[#out + 1] = { kind = 7, label = "Update now", act = "run" }
            out[#out + 1] = { kind = 7, label = "Later", act = "later" }
            return out
        end,
        press = function(r)
            shell.close_pop()
            shell.request("updates", r.act)
        end,
    })

    build()
end
