-- Calculator: a sum typed in the launcher, worked out by a small parser of
-- its own (numbers, + − × ÷ ^ %, brackets, a few functions and constants);
-- nothing typed is ever run as code. Enter copies the answer.

local parse = require("parse")

local function opt(k, default)
    local v = victi.options[k]
    if v == nil then
        return default
    end
    return v
end

-- A number as a person writes it: no trailing zeros, at most `decimals`.
local function show(x)
    if x ~= x then
        return nil
    end
    if x == math.huge or x == -math.huge then
        return nil
    end
    if math.abs(x) >= 1e15 or (x ~= 0 and math.abs(x) < 1e-9) then
        return string.format("%.6g", x)
    end
    local s = string.format("%." .. tostring(math.floor(opt("decimals", 10))) .. "f", x)
    if string.find(s, "%.") then
        s = string.gsub(s, "0+$", "")
        s = string.gsub(s, "%.$", "")
    end
    if s == "-0" then
        s = "0"
    end
    return s
end

local last = {} -- result id → its text

victi.search(function(query)
    local q = string.gsub(query, "^%s*=%s*", "")
    -- Without "=", only what looks like a sum: a digit and an operator or a function.
    local asked = string.match(query, "^%s*=") ~= nil
    if not asked and not (string.find(q, "%d") and string.find(q, "[%+%-%*/%^%%×÷²(]")) then
        return {}
    end
    local ok, v = pcall(parse, q)
    if not ok or type(v) ~= "number" then
        if asked then
            return { { id = "error", title = "Cannot work that out", subtitle = tostring(v):gsub("^.-:%d+: ", ""), icon = "warning" } }
        end
        return {}
    end
    local s = show(v)
    if s == nil then
        return {}
    end
    last = { answer = s }
    return { { id = "answer", title = s, subtitle = q .. " =   Enter copies it", icon = "calculator" } }
end)

victi.on("result", function(id)
    local s = last[id]
    if s then
        victi.clipboard.copy(s)
    end
end)
