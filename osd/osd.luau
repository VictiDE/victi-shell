-- The on-screen display's logic: it makes the changes the keys ask for and
-- shows them, and shows the changes the services report. Each showing
-- lasts `hold_ms` (the scene's fact, 1.6 s) from the last change; a new one
-- replaces what is shown.
--
-- Where a showing goes is decided when it starts, for all of it: out of the
-- centre island of the primary output's bar, as a drop (the earlier design's), when that
-- bar is there to be seen; else this scene's own pill. The bar is there when
-- the shell runs one (`osd.bar`), the compositor draws materials (the drop is
-- one glass with the island; without them the bar's sheets are separate and
-- the display is the pill, as before), no full-screen window covers the
-- output (metator hides the bar then: its state says so) and the bar on that
-- output takes the order. The bar is told with `text osd.line` (bar.luau).

local STEP = 0.05
local timer = nil

-- The last reports, to tell a change from a repeat (and the first report,
-- which is not a change, from the ones after it).
local audio = nil
local light = nil

local function percent(v)
    return tostring(math.floor((v or 0) * 100 + 0.5)) .. "%"
end

-- What is being shown, and where: nil (nothing), "probing" (finding out
-- where), "bar" or "pill".
local burst = nil
local pending = nil
local seq = 0

local function materials_on()
    return (fact["contrast.fill.r"] or 0) + (fact["contrast.fill.g"] or 0) + (fact["contrast.fill.b"] or 0) > 0.001
end

local function bar_scene()
    return "victi-bar-" .. (text["osd.where"] or "")
end

-- One line for the bar: "SEQ 1 KIND LEVEL QUIET VALUE", or "SEQ 0" to go.
local function tell_bar(on_)
    seq += 1
    local line
    if on_ then
        local value = string.gsub(pending.value or "", "%c", " ")
        line = string.format("%d 1 %s %.3f %d %s", seq, pending.kind, pending.level or 0, pending.quiet and 1 or 0, value)
    else
        line = tostring(seq) .. " 0"
    end
    local ok, e = pcall(sys.call, "say", bar_scene(), "text osd.line " .. line)
    if not ok then
        log("osd: the bar did not take it:", e)
    end
    return ok
end

-- Whether a full-screen window covers the output `name` in metator's state
-- (`metator msg state`), as the shell finds it for the dock: full-screen,
-- shown, the one its workspace's focus is on, and over the whole output.
local function covered(raw, name)
    local ok, reply = pcall(json.decode, raw or "")
    if not ok or type(reply) ~= "table" then
        return false
    end
    local st = reply.state or reply
    local area = nil
    for _, o in ipairs(st.outputs or {}) do
        if o.name == name then
            area = o.rect
        end
    end
    if type(area) ~= "table" then
        return false
    end
    local wins = st.windows or {}
    for _, w in ipairs(wins) do
        local r = w.rect
        if w.fullscreen and w.visible and w.output == name and type(r) == "table" then
            local latest = true
            for _, x in ipairs(wins) do
                if x.workspace_id == w.workspace_id and x.output == name and (x.focused_at or 0) > (w.focused_at or 0) then
                    latest = false
                end
            end
            if latest and r[1] <= area[1] and r[2] <= area[2]
                and r[1] + r[3] >= area[1] + area[3] and r[2] + r[4] >= area[2] + area[4] then
                return true
            end
        end
    end
    return false
end

local function hide()
    timer = nil
    if burst == "bar" then
        tell_bar(false)
    end
    burst = nil
    fact.shown = false
    fact.in_bar = false
end

local function display()
    local p = pending
    fact["osd.kind"] = p.kind
    text["osd.label"] = p.label
    text["osd.value"] = p.value
    fact["osd.level"] = p.level or 0
    fact["osd.quiet"] = p.quiet and true or false
    if burst == "bar" and not tell_bar(true) then
        burst = "pill"
    end
    if burst == "pill" then
        fact.shown = true
    end
    fact.in_bar = burst == "bar"
    if timer then
        cancel(timer)
    end
    timer = after(fact.hold_ms, hide)
end

local function show(kind, label, value, level, quiet)
    pending = { kind = kind, label = label, value = value, level = level, quiet = quiet }
    if burst == nil then
        -- The primary output now; while shown, it stays where it is.
        text["osd.where"] = text["out.primary"]
    end
    if burst == "probing" then
        return
    elseif burst ~= nil then
        display()
        return
    end
    if not fact["osd.bar"] or not materials_on() or (text["out.primary"] or "") == "" then
        burst = "pill"
        display()
        return
    end
    burst = "probing"
    local ok = pcall(run, "metator", { "msg", "state" }, function(out, code)
        burst = if code == 0 and covered(out, text["osd.where"]) then "pill" else "bar"
        display()
    end)
    if not ok then
        burst = "bar"
        display()
    end
end

local function show_volume(volume, muted)
    show("volume", "Volume", muted and "Muted" or percent(volume), volume, muted)
end

local function show_mic(level, muted)
    show("mic", "Microphone", muted and "Muted" or percent(level), level, muted)
end

local function show_light(level)
    show("brightness", "Brightness", percent(level), level, false)
end

-- Gone now, wherever it is (`emit hide_now`: the checks).
on("hide_now", function()
    if burst ~= nil and burst ~= "probing" then
        if timer then
            cancel(timer)
        end
        hide()
    end
end)

-- ── what the services report ────────────────────────────────────

sys.watch("audio", function(a)
    local now = { volume = a.volume or 0, muted = a.muted and true or false, input = a.input, input_muted = a.input_muted and true or false }
    if audio ~= nil then
        if math.abs(now.volume - audio.volume) > 0.004 or now.muted ~= audio.muted then
            show_volume(now.volume, now.muted)
        elseif now.input ~= nil and audio.input ~= nil
            and (math.abs(now.input - audio.input) > 0.004 or now.input_muted ~= audio.input_muted) then
            show_mic(now.input, now.input_muted)
        end
    end
    audio = now
end)

sys.watch("brightness", function(b)
    local now = { present = b.present and true or false, level = b.level or 0 }
    if light ~= nil and now.present and math.abs(now.level - light.level) > 0.004 then
        show_light(now.level)
    end
    light = now
end)

-- ── the keys (victi-shell msg osd …) ────────────────────────────

-- A step, held to 0..1 and to whole steps (62 % goes to 65 %, not 67 %).
local function stepped(v, d)
    local n = math.floor((v + d) / STEP + 0.5) * STEP
    return math.max(0, math.min(1, n))
end

local function volume_by(d)
    if audio == nil then
        return
    end
    local target = stepped(audio.volume, d)
    -- Turning it up while muted turns it on, as a hardware knob would.
    if d > 0 and audio.muted then
        pcall(sys.call, "audio.mute", false)
    end
    local ok, e = pcall(sys.call, "audio.volume", target)
    if not ok then
        log("volume:", e)
    end
    local muted = audio.muted and d <= 0
    show_volume(target, muted)
    -- What was asked for is what the next key starts from, before the
    -- service has reported it (a key pressed right after mute unmutes; two
    -- quick presses make two steps); its report then is not a change.
    if ok then
        audio.volume = target
        audio.muted = muted
    end
end

on("vol_up", function()
    volume_by(STEP)
end)
on("vol_down", function()
    volume_by(-STEP)
end)
on("vol_mute", function()
    if audio == nil then
        return
    end
    local ok = pcall(sys.call, "audio.mute")
    show_volume(audio.volume, not audio.muted)
    if ok then
        audio.muted = not audio.muted
    end
end)
on("mic_mute", function()
    if audio == nil or audio.input == nil then
        return
    end
    pcall(sys.call, "audio.input_mute")
    show_mic(audio.input, not audio.input_muted)
end)

local function light_by(d)
    -- Nothing to show or change without a backlight.
    if light == nil or not light.present then
        return
    end
    local target = math.max(0.01, stepped(light.level, d))
    local ok, e = pcall(sys.call, "brightness.level", target)
    if not ok then
        log("brightness:", e)
    end
    show_light(target)
end

on("bright_up", function()
    light_by(STEP)
end)
on("bright_down", function()
    light_by(-STEP)
end)

-- ── the keyboard, as the supervisor relays it ───────────────────

on("show_layout", function()
    show("layout", "Keyboard layout", text["osd.layout"], 0, false)
end)
on("show_caps", function()
    local on_ = fact["osd.caps"]
    show("caps", "Caps Lock", on_ and "On" or "Off", 0, not on_)
end)
on("show_num", function()
    local on_ = fact["osd.num"]
    show("num", "Num Lock", on_ and "On" or "Off", 0, not on_)
end)
