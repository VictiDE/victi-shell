-- The status modules: which services answer on this machine (a module whose
-- service never reports takes no room), the volume's wheel and mute, and the
-- tooltips' words. The values themselves fill the scene's `service` fields
-- with no logic.

local function percent(v)
    return tostring(math.floor((v or 0) * 100 + 0.5)) .. " %"
end

return function(shell)
    -- ── network ──────────────────────────────────────────────────
    sys.watch("network", function(n)
        fact.net_ok = true
        local tip
        if not n.online then
            tip = if n.airplane then "Airplane mode" else "Offline"
        elseif n.kind == "wifi" then
            tip = "Wi-Fi · " .. ((n.name ~= nil and n.name ~= "") and n.name or "connected") .. " · " .. tostring(math.floor(n.strength or 0)) .. " %"
        elseif n.kind == "wired" then
            tip = "Wired" .. ((n.name ~= nil and n.name ~= "") and (" · " .. n.name) or "")
        else
            tip = "Online" .. ((n.name ~= nil and n.name ~= "") and (" · " .. n.name) or "")
        end
        text["net.tip"] = tip
        -- The network's sheet (logic/sheets.luau).
        if shell.on_network then
            shell.on_network(n)
        end
    end)

    -- ── sound ────────────────────────────────────────────────────
    sys.watch("audio", function(a)
        fact.audio_ok = true
    end)

    on("vol_step", function(notches)
        local ok, e = pcall(sys.call, "audio.step", 0.05 * (notches or 0))
        if not ok then
            log("volume:", e)
        end
    end)

    on("vol_mute", function()
        pcall(sys.call, "audio.mute")
    end)

    -- ── battery ──────────────────────────────────────────────────
    sys.watch("battery", function(b)
        if b.present then
            local state = b.charging and "charging" or "on battery"
            text["battery.tip"] = "Battery " .. tostring(math.floor(b.percent or 0)) .. " % · " .. state
        end
    end)

    shell.percent = percent
end
