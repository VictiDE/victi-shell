-- The player's sums and decisions, with no globals of the scene's: the
-- supervisor's tests load this file on its own and run it as the scene does
-- (supervisor/tests/player_logic.rs).

local M = {}

-- The most lines of lyrics the scene holds (`model lyr max …` in player.scn).
M.MAX_LINES = 120
-- How far ahead of the player the line being sung is taken: it shows as it
-- is sung, not after.
M.AHEAD = 0.25
-- A step of the keys: seconds for ← →, the player's volume for ↑ ↓.
M.SEEK_STEP = 5
M.VOLUME_STEP = 0.05

local function clamp(x, a, b)
    if x < a then
        return a
    elseif x > b then
        return b
    end
    return x
end

-- Seconds as a clock writes them: 1:07, 1:02:07 past the hour, -0:42 for
-- what is left. Whole seconds, cut, never rounded up past the end.
function M.clock(seconds)
    seconds = tonumber(seconds) or 0
    if seconds ~= seconds or seconds == math.huge or seconds == -math.huge then
        return "0:00"
    end
    local sign = ""
    if seconds < 0 then
        sign = "-"
        seconds = -seconds
    end
    local s = math.floor(seconds)
    local h, m = s // 3600, (s % 3600) // 60
    s = s % 60
    if h > 0 then
        return string.format("%s%d:%02d:%02d", sign, h, m, s)
    end
    return string.format("%s%d:%02d", sign, m, s)
end

-- Where a press or a drag along the progress line goes: `frac` of the song,
-- held inside it and short of its very end (a seek past the end goes to the
-- next song). nil when the song has no length to seek in.
function M.seek_target(frac, length)
    length = tonumber(length) or 0
    if length <= 0 then
        return nil
    end
    return clamp((tonumber(frac) or 0) * length, 0, math.max(length - 1, 0))
end

-- `delta` seconds from `pos` (← → keys), held inside the song the same way.
function M.step_target(pos, delta, length)
    length = tonumber(length) or 0
    local to = math.max((tonumber(pos) or 0) + (tonumber(delta) or 0), 0)
    if length > 0 then
        to = math.min(to, math.max(length - 1, 0))
    end
    return to
end

-- The player's volume moved by `delta`, on whole steps of VOLUME_STEP and
-- inside 0..1 (0.62 up is 0.65, not 0.67).
function M.volume_step(volume, delta)
    local v = tonumber(volume) or 0
    local d = tonumber(delta) or 0
    local steps = v / M.VOLUME_STEP
    if d > 0 then
        steps = math.floor(steps + 1e-6) + math.max(1, math.floor(d / M.VOLUME_STEP + 0.5))
    elseif d < 0 then
        steps = math.ceil(steps - 1e-6) - math.max(1, math.floor(-d / M.VOLUME_STEP + 0.5))
    else
        return clamp(v, 0, 1)
    end
    return clamp(steps * M.VOLUME_STEP, 0, 1)
end

-- What the orders do to the player: { shown, where }. `order` is "open",
-- "close", "toggle", "open_here", "toggle_here" or "gone" (nothing to play
-- for a while). It opens on `here` (a bar's output) or else where the person
-- is (`current`), and stays on that output while it is open: an order to
-- open it again does not move it.
function M.reduce(state, order, here, current)
    local shown = state and state.shown or false
    local where = state and state.where or ""
    local function opened(on)
        if shown then
            return { shown = true, where = where }
        end
        if on == nil or on == "" then
            on = current or ""
        end
        return { shown = true, where = on }
    end
    if order == "open" then
        return opened(nil)
    elseif order == "open_here" then
        return opened(here)
    elseif order == "toggle" then
        if shown then
            return { shown = false, where = where }
        end
        return opened(nil)
    elseif order == "toggle_here" then
        if shown then
            return { shown = false, where = where }
        end
        return opened(here)
    elseif order == "close" or order == "gone" then
        return { shown = false, where = where }
    end
    return { shown = shown, where = where }
end

-- What the supervisor may send lrclib.net for a track: its artist, title,
-- album and length, and nothing else. nil when there is nothing to ask
-- (no title).
function M.lyrics_question(track)
    if type(track) ~= "table" then
        return nil
    end
    local function trim(s)
        return (string.gsub(tostring(s or ""), "^%s*(.-)%s*$", "%1"))
    end
    local title = trim(track.title)
    if title == "" then
        return nil
    end
    local length = tonumber(track.length) or 0
    return {
        artist = trim(track.artist),
        title = title,
        album = trim(track.album),
        length = length > 0 and math.floor(length + 0.5) or 0,
    }
end

-- The same track, as one string: what tells an answer for this song from
-- one for the song before.
function M.track_key(q)
    if not q then
        return ""
    end
    return table.concat({ q.artist, q.title, q.album, tostring(q.length) }, "\n")
end

-- The supervisor's answer (`text lyrics.data`, decoded) as the scene shows
-- it: { mode, rows }. `mode` is "synced", "plain", "missing", "loading" or
-- "off"; `rows` the model's records { t, words, gap } (t -1 for plain text;
-- `gap` an instrumental line with no words), at most MAX_LINES.
function M.lyrics_rows(answer)
    if type(answer) ~= "table" then
        return { mode = "missing", rows = {} }
    end
    local state = tostring(answer.state or "missing")
    if state ~= "synced" and state ~= "plain" then
        if state ~= "off" and state ~= "loading" then
            state = "missing"
        end
        return { mode = state, rows = {} }
    end
    local rows = {}
    for _, l in ipairs(answer.lines or {}) do
        if #rows >= M.MAX_LINES then
            break
        end
        local words, t
        if type(l) == "table" then
            t = tonumber(l.t or l[1])
            words = l.text or l[2]
        else
            words = l
        end
        words = tostring(words or "")
        if state == "plain" then
            t = -1
        end
        rows[#rows + 1] = { t = t or -1, words = words, gap = string.match(words, "^%s*$") ~= nil }
    end
    if #rows == 0 then
        return { mode = "missing", rows = {} }
    end
    return { mode = state, rows = rows }
end

-- The line being sung at `pos` seconds: the last that has started, counted
-- from 0, AHEAD early; -1 before the first (and for plain text). The scene
-- works the same out on every frame (`lyr_cur` in player.scn); this one
-- answers a press on a line and the tests.
function M.line_at(rows, pos)
    local found = -1
    local lo, hi = 1, #(rows or {})
    pos = (tonumber(pos) or 0) + M.AHEAD
    while lo <= hi do
        local mid = (lo + hi) // 2
        local t = rows[mid].t
        if t >= 0 and t <= pos then
            found = mid - 1
            lo = mid + 1
        else
            hi = mid - 1
        end
    end
    return found
end

-- Which of `players` (scaena's list, { id, name, … }) is the one reported
-- (`player`, its bus name), counted from 0; -1 when none is.
function M.player_index(players, player)
    for i, p in ipairs(players or {}) do
        if p.id == player then
            return i - 1
        end
    end
    return -1
end

-- The next player of the list after the one reported, round the end (`dir`
-- 1 or -1); nil with fewer than two.
function M.next_player(players, player, dir)
    local n = #(players or {})
    if n < 2 then
        return nil
    end
    local i = M.player_index(players, player)
    if i < 0 then
        i = 0
    end
    return players[((i + (dir or 1)) % n) + 1].id
end

return M
