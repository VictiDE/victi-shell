-- What plays, for the bar's now-playing element (modules/nowplaying.scn):
-- scaena's `media` service, the player it reports (the one playing, else
-- the one that played last). Shown while it plays; a pause made from the
-- bar keeps it shown (the next press plays again), any other pause, or the
-- player gone, takes it away.

return function(shell)
    local playing = false
    local held = false
    local line = nil

    local function update(m)
        m = m or {}
        playing = m.playing and true or false
        local title = m.title or ""
        local artist = m.artist or ""
        if playing or title == "" or (m.player or "") == "" then
            held = false
        end
        local now = title
        if artist ~= "" and title ~= "" then
            now = title .. " — " .. artist
        end
        if now ~= line then
            line = now
            text["np.line"] = string.gsub(now, "%c", " ")
            emit("np_restart")
        end
        fact["np.playing"] = playing
        text["np.state"] = if playing then "playing" else "paused"
        fact["np.on"] = title ~= "" and (playing or held)
    end

    sys.watch("media", update)

    local function toggle()
        if playing then
            held = true
        end
        local ok, e = pcall(sys.call, "media.toggle")
        if not ok then
            log("media.toggle:", e)
        end
    end
    shell.media_toggle = toggle
    on("np_press", toggle)

    -- The full-screen player, on this monitor: only where it is installed.
    on("np_player", function()
        if fact["player.ok"] then
            shell.request("player", "toggle")
        end
    end)
end
