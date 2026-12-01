-- The status sheets (modules/netsheet.scn, btsheet.scn, powersheet.scn,
-- updsheet.scn): what their rows do, the keyboard in them, and the lists
-- the services give that the scene cannot sort or filter itself (the
-- paired Bluetooth devices, the updates' JSON). Nothing here draws.
--
-- A row's press is `sheet_press(k)` (sheets.scn numbers them); a command
-- that fails says why on the sheet, never in a dialog.

local PROFILES = { "power-saver", "balanced", "performance" }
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

return function(shell)
    local net = {}          -- what the network service said last
    local nets = {}         -- the networks the sheet lists, in its order
    local bt = {}
    local devices = {}      -- the paired devices the sheet lists
    local pp = {}
    local scanning = false
    local said_bt = ""      -- a command of Bluetooth's that failed, and why

    local function open(which)
        return fact.sheet == which
    end

    local scan -- below

    local function close()
        fact.sheet = "none"
        -- What the logic sets is not heard back as a change: the scan's
        -- lease is let go here too.
        scan(false)
    end

    -- ── the network ──────────────────────────────────────────────
    function shell.on_network(n)
        net = n
        nets = {}
        for i, x in ipairs(n.networks or {}) do
            if i > 6 then
                break
            end
            nets[i] = x
        end
        local e = n.error or "none"
        fact["net.err"] = e ~= "none" and NET_ERRORS[e] ~= nil
        text["net.say"] = NET_ERRORS[e] or ""
    end

    -- A scan while the network's sheet shows the list, and only then (the
    -- service's lease; it rescans every 20 s while it holds).
    function scan(on)
        if on ~= scanning then
            scanning = on
            pcall(sys.call, "network.scan", on)
        end
    end

    -- ── Bluetooth ────────────────────────────────────────────────
    local function bt_said(e)
        said_bt = e or ""
        fact["bt.err"] = said_bt ~= ""
        text["bt.say"] = said_bt
    end

    sys.watch("bluetooth", function(v)
        bt = v
        fact.bt_ok = v.running == true and v.present == true
        local paired = {}
        local any = false
        for _, d in ipairs(v.devices or {}) do
            if d.paired then
                paired[#paired + 1] = {
                    name = (d.name ~= nil and d.name ~= "") and d.name or d.address,
                    address = d.address,
                    connected = d.connected == true,
                    battery = d.battery or -1,
                    kind = KINDS[d.kind or ""] or 0,
                }
                any = any or d.connected == true
            end
        end
        -- The connected first, then by name.
        table.sort(paired, function(a, b)
            if a.connected ~= b.connected then
                return a.connected
            end
            return string.lower(a.name) < string.lower(b.name)
        end)
        devices = {}
        for i, d in ipairs(paired) do
            if i > 6 then
                break
            end
            devices[i] = d
        end
        model.bt_rows = devices
        fact["bt.any"] = any
        local tip = "Bluetooth"
        if not v.powered then
            tip = "Bluetooth off"
        elseif any then
            local names = {}
            for _, d in ipairs(devices) do
                if d.connected then
                    names[#names + 1] = d.name
                end
            end
            tip = "Bluetooth · " .. table.concat(names, ", ")
        end
        text["bt.tip"] = tip
        if v.error ~= nil and v.error ~= "" then
            bt_said(v.error)
        end
    end)

    -- ── the power profile ────────────────────────────────────────
    local function power_notes(v)
        local notes = {}
        if v.degraded == "lap-detected" then
            notes[#notes + 1] = "Performance is held back: the computer is on a lap"
        elseif v.degraded == "high-operating-temperature" then
            notes[#notes + 1] = "Performance is held back: the computer is too hot"
        elseif v.degraded ~= nil and v.degraded ~= "" then
            notes[#notes + 1] = "Performance is held back (" .. v.degraded .. ")"
        end
        for _, h in ipairs(v.holds or {}) do
            local who = (h.app ~= nil and h.app ~= "") and h.app or "A program"
            local why = (h.reason ~= nil and h.reason ~= "") and (": " .. h.reason) or ""
            notes[#notes + 1] = who .. " holds " .. (h.profile or "a profile") .. why
            break
        end
        text["pw.note"] = table.concat(notes, " · ")
        fact["pw.notes"] = if #notes > 0 then 1 else 0
    end

    sys.watch("power", function(v)
        pp = v
        power_notes(v)
    end)

    local function offered(i)
        if i == 1 then
            return pp.saver == true
        elseif i == 3 then
            return pp.performance == true
        end
        return pp.present == true
    end

    -- ── the updates ──────────────────────────────────────────────
    on("text:upd.list", function()
        local ok, list = pcall(json.decode, text["upd.list"] or "[]")
        local rows = {}
        if ok and type(list) == "table" then
            for i, u in ipairs(list) do
                if i > 8 then
                    break
                end
                rows[i] = { name = u.n or "", from = u.o or "", to = u.v or "" }
            end
        end
        model.upd_rows = rows
    end)

    -- ── the rows each sheet has, in their order ──────────────────
    local function stops()
        local s = {}
        if open("net") then
            if net.wifi_device then
                s[#s + 1] = 0
            end
            if net.wifi and net.wifi_device and not net.airplane then
                for i = 1, #nets do
                    s[#s + 1] = i
                end
            end
            s[#s + 1] = 8
            s[#s + 1] = 9
        elseif open("bt") then
            s[#s + 1] = 0
            if bt.powered then
                for i = 1, #devices do
                    s[#s + 1] = i
                end
            end
            s[#s + 1] = 9
        elseif open("pwr") then
            if pp.present then
                for i = 1, 3 do
                    if offered(i) then
                        s[#s + 1] = 9 + i
                    end
                end
            end
            s[#s + 1] = 9
        elseif open("upd") then
            s = { 0, 1 }
        end
        return s
    end

    local function place_of(list, k)
        for i, x in ipairs(list) do
            if x == k then
                return i
            end
        end
        return nil
    end

    on("sheet_opened", function()
        bt_said("")
        -- The keyboard starts on what is on (the profile in use), else the first row.
        local s = stops()
        local k = s[1] or -1
        if open("pwr") and pp.active ~= nil and pp.active >= 0 and offered(pp.active + 1) then
            k = 10 + pp.active
        end
        fact.sk = k
    end)

    on("sheet_move", function(dir)
        local s = stops()
        if #s == 0 then
            return
        end
        local at = place_of(s, fact.sk)
        if at == nil then
            at = if dir > 0 then 0 else #s + 1
        end
        at = math.clamp(at + dir, 1, #s)
        fact.sk = s[at]
    end)

    local function press(k)
        if k == nil then
            return
        end
        if open("net") then
            if k == 0 then
                local ok, e = pcall(sys.call, "network.wifi", not (net.wifi == true))
                if not ok then
                    log("wifi:", e)
                end
            elseif k >= 1 and k <= 6 then
                local n = nets[k]
                if n ~= nil and not n.active then
                    -- A saved network is joined as it was saved; a new
                    -- secured one makes NetworkManager ask the network
                    -- dialog (the session's secret agent) for its password.
                    local ok, e = pcall(sys.call, "network.connect", n.ssid)
                    if not ok then
                        log("connect:", e)
                    end
                end
            elseif k == 8 then
                pcall(sys.call, "network.airplane", not (net.airplane == true))
            elseif k == 9 then
                close()
                shell.request("settings", "network")
            end
        elseif open("bt") then
            if k == 0 then
                local ok, e = pcall(sys.call, "bluetooth.power", not (bt.powered == true))
                if not ok then
                    bt_said(tostring(e))
                end
            elseif k >= 1 and k <= 6 then
                local d = devices[k]
                if d ~= nil then
                    local what = if d.connected then "bluetooth.disconnect" else "bluetooth.connect"
                    local ok, e = pcall(sys.call, what, d.address)
                    if not ok then
                        bt_said(tostring(e))
                    end
                end
            elseif k == 9 then
                close()
                shell.request("settings", "bluetooth")
            end
        elseif open("pwr") then
            if k >= 10 and k <= 12 then
                fact.sk = k
                local i = k - 9
                if offered(i) and pp.active ~= i - 1 then
                    local ok, e = pcall(sys.call, "power.profile", PROFILES[i])
                    if not ok then
                        text["pw.note"] = tostring(e)
                        fact["pw.notes"] = 1
                    end
                end
            elseif k == 9 then
                close()
                shell.request("settings", "power")
            end
        elseif open("upd") then
            if k == 0 then
                close()
                shell.request("updates", "run")
            elseif k == 1 then
                close()
                shell.request("updates", "later")
            end
        end
    end
    on("sheet_press", press)

    -- Left and Right on the profiles choose the one beside.
    on("sheet_side", function(dir)
        if open("pwr") and fact.sk >= 10 and fact.sk <= 12 then
            local i = fact.sk - 10 + 1
            repeat
                i += dir
            until i < 1 or i > 3 or offered(i)
            if i >= 1 and i <= 3 then
                fact.sk = 9 + i
                press(9 + i)
            end
        end
    end)

    on("fact:sheet", function()
        scan(open("net"))
    end)
end
