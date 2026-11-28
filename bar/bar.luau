-- The bar's logic: it finds out the time and tells the scene. Nothing here
-- draws or places anything.

-- The clock shows hours and minutes. It is written now, and then again at
-- the start of every minute: a timer aimed at the next minute, not one that
-- wakes up every second.
local function show()
    text.clock_text = os.date("%H:%M")
end

local function schedule()
    show()
    local seconds = tonumber(os.date("%S")) or 0
    -- A little past the minute, so the new minute is the one that is read.
    after((60 - seconds) * 1000 + 50, schedule)
end

schedule()
