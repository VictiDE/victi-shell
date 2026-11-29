-- The on-screen display's logic: it makes the changes the keys ask for and
-- shows them, and shows the changes the services report. Each showing
-- lasts `hold_ms` (the scene's fact, 1.6 s) from the last change; a new one
-- replaces what is shown.

local STEP = 0.05
local timer = nil

-- The last reports, to tell a change from a repeat (and the first report,
-- which is not a change, from the ones after it).
local audio = nil
local light = nil

local function percent(v)
    return tostring(math.floor((v or 0) * 100 + 0.5)) .. "%"
end

local function show(kind, label, value, level, quiet)
    fact["osd.kind"] = kind
    text["osd.label"] = label
    text["osd.value"] = value
    fact["osd.level"] = level or 0
    fact["osd.quiet"] = quiet and true or false
    if not fact.shown then
        -- The primary output now; while shown, it stays where it is.
        text["osd.where"] = text["out.primary"]
    end
    fact.shown = true
    if timer then
        cancel(timer)
    end
    timer = after(fact.hold_ms, function()
        timer = nil
        fact.shown = false
    end)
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
