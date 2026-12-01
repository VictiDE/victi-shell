-- The player's logic: opening and closing it, the media commands, the two
-- slots the cover fades through, and the lyrics, which the supervisor
-- fetches when [player] lyrics allows it ("SEQ lyrics JSON" in
-- `player.req`, the answer in `text lyrics.data`).
--
-- The sums and decisions are in logic/core.luau, which the supervisor's
-- tests run on their own.

local core = require("logic/core")

local seq = 0
local function request(...)
    seq += 1
    local words = { tostring(seq) }
    for _, w in ipairs({ ... }) do
        words[#words + 1] = tostring(w)
    end
    text["player.req"] = table.concat(words, " ")
end

-- What the media service said last (sys.watch), for the commands and the
-- choices: the logic cannot read the scene's own copy of it.
local media = {}
local state = { shown = false, where = "" }

local function call(what, ...)
    local ok, err = pcall(sys.call, what, ...)
    if not ok then
        log("player: " .. what .. ": " .. tostring(err))
    end
end

-- ── the lyrics ───────────────────────────────────────────────────

local asked_key = "" -- the track the lyrics shown (or asked for) belong to
local lines = {} -- the rows of the model, as core.lyrics_rows made them

local function show_lyrics(mode, rows)
    lines = rows
    model.lyr = rows
    fact.lyr_mode = mode
    fact.plain_off = 0
end

-- Asks for the lyrics of what plays now, once per track, only while the
-- player is shown and [player] lyrics is on (`player.lyrics`, from the
-- supervisor, which also refuses while it is off).
local function want_lyrics()
    if not state.shown or not fact["player.lyrics"] then
        return
    end
    local q = core.lyrics_question(media)
    local key = core.track_key(q)
    if key == asked_key then
        return
    end
    asked_key = key
    if not q then
        show_lyrics("missing", {})
        return
    end
    -- The last song's lines stay until the answer comes (no rearranging the
    -- screen twice); their mode says they are on their way.
    fact.lyr_loading = true
    request("lyrics", json.encode(q))
end

on("text:lyrics.data", function(data)
    local ok, answer = pcall(json.decode, data or "")
    if not ok or type(answer) ~= "table" then
        return
    end
    -- An answer for a song that is no longer playing is not shown.
    if answer.key ~= nil and answer.key ~= asked_key then
        return
    end
    fact.lyr_loading = false
    local shown = core.lyrics_rows(answer)
    show_lyrics(shown.mode, shown.rows)
end)

on("fact:player.lyrics", function(on)
    if not on then
        asked_key = ""
        fact.lyr_loading = false
        show_lyrics("off", {})
    else
        want_lyrics()
    end
end)

-- ── the cover, through two slots ─────────────────────────────────

-- A new cover goes into the slot behind, which comes forward and fades in
-- over the other once it has had a moment to load; the old one goes when
-- it is covered. With no cover both fade out.
local art_now = ""
local front = 0
local swap_timer, drop_timer = nil, nil

local function show_art(path)
    if path == art_now then
        return
    end
    art_now = path
    if swap_timer then
        cancel(swap_timer)
        swap_timer = nil
    end
    if drop_timer then
        cancel(drop_timer)
        drop_timer = nil
    end
    if path == "" then
        fact.art_a_on = false
        fact.art_b_on = false
        return
    end
    local slot = front == 0 and "b" or "a"
    text["art." .. slot] = path
    swap_timer = after(250, function()
        swap_timer = nil
        front = slot == "a" and 0 or 1
        fact.art_front = front
        fact["art_" .. slot .. "_on"] = true
        drop_timer = after(900, function()
            drop_timer = nil
            fact["art_" .. (slot == "a" and "b" or "a") .. "_on"] = false
        end)
    end)
end

-- ── what plays ───────────────────────────────────────────────────

local gone_timer = nil

local function set_shown(next_state)
    local was = state.shown
    state = next_state
    if state.shown and state.where ~= text["player.where"] then
        text["player.where"] = state.where
    end
    fact.shown = state.shown
    if state.shown and not was then
        fact.kb_used = false
        -- MPRIS does not say where a song is as it plays: asking again for
        -- the choice that stands has the service read it now.
        local chosen = ""
        for _, p in ipairs(media.players or {}) do
            if p.chosen then
                chosen = p.id
            end
        end
        call("media.choose", chosen)
        want_lyrics()
    end
end

local function order(what)
    set_shown(core.reduce(state, what, text["out.here"], text["out.current"]))
end

local function nothing_to_play()
    return (media.player or "") == ""
end

-- Nothing to play for 4 s while open (the player quit, or it opened with
-- none): it closes itself.
local function watch_gone()
    if state.shown and nothing_to_play() then
        if not gone_timer then
            gone_timer = after(4000, function()
                gone_timer = nil
                if nothing_to_play() then
                    order("gone")
                end
            end)
        end
    elseif gone_timer then
        cancel(gone_timer)
        gone_timer = nil
    end
end

sys.watch("media", function(m)
    media = m or {}
    fact.src_cur = core.player_index(media.players, media.player)
    fact.has_player = not nothing_to_play()
    show_art(media.art or "")
    want_lyrics()
    watch_gone()
end)

on("toggle", function()
    order("toggle")
    watch_gone()
end)
on("open", function()
    order("open")
    watch_gone()
end)
on("toggle_here", function()
    order("toggle_here")
    watch_gone()
end)
on("open_here", function()
    order("open_here")
    watch_gone()
end)
on("close", function()
    order("close")
    watch_gone()
end)

-- ── the commands ─────────────────────────────────────────────────

on("play_pause", function()
    call("media.toggle")
end)
on("next_track", function()
    call("media.next")
end)
on("prev_track", function()
    call("media.previous")
end)
on("seek_frac", function(frac)
    if not media.can_seek then
        return
    end
    local to = core.seek_target(frac, media.length)
    if to then
        call("media.seek", to)
    end
end)
-- To that second of the song (the keys, a line of the lyrics): the scene
-- works it out from where the song is on its own clock.
on("seek_to", function(seconds)
    if not media.can_seek then
        return
    end
    call("media.seek", core.step_target(seconds, 0, media.length))
end)
on("shuffle_t", function()
    if media.can_control then
        call("media.shuffle")
    end
end)
on("loop_t", function()
    if media.can_control then
        call("media.loop")
    end
end)
on("vol_set", function(v)
    if media.can_control then
        call("media.volume", math.max(0, math.min(1, tonumber(v) or 0)))
    end
end)
on("vol_step", function(dir)
    if media.can_control then
        call("media.volume", core.volume_step(media.volume, (tonumber(dir) or 0) * core.VOLUME_STEP))
    end
end)
on("choose", function(k)
    local p = (media.players or {})[(tonumber(k) or -1) + 1]
    if p then
        call("media.choose", p.id)
    end
end)
on("choose_next", function(dir)
    local id = core.next_player(media.players, media.player, tonumber(dir) or 1)
    if id then
        call("media.choose", id)
    end
end)
