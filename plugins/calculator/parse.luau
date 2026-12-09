-- A sum, read and worked out: a recursive descent over its characters.
--
--   sum     = term { ("+" | "-") term }
--   term    = power { ("*" | "/" | "×" | "÷" | "%" | implicit) power }
--   power   = unary [ ("^" | "**") power ] [ "²" | "³" ]
--   unary   = ("-" | "+") unary | atom [ "%" ]
--   atom    = number | name [ "(" sum ")" ] | "(" sum ")"
--
-- "15 % of 80" and "80 + 15%" read as people mean them.

local FUNCTIONS = {
    sqrt = math.sqrt, abs = math.abs, ln = math.log, exp = math.exp,
    log = function(x) return math.log(x, 10) end,
    sin = math.sin, cos = math.cos, tan = math.tan,
    asin = math.asin, acos = math.acos, atan = math.atan,
    floor = math.floor, ceil = math.ceil, round = function(x) return math.floor(x + 0.5) end,
}
local CONSTANTS = { pi = math.pi, ["π"] = math.pi, e = math.exp(1), tau = 2 * math.pi }

return function(text: string): number
    local s = string.lower(text)
    s = string.gsub(s, "×", "*")
    s = string.gsub(s, "÷", "/")
    s = string.gsub(s, "−", "-")
    s = string.gsub(s, "²", "^2")
    s = string.gsub(s, "³", "^3")
    s = string.gsub(s, ",", ".")
    s = string.gsub(s, "%s+of%s+", "*")
    s = string.gsub(s, "%s+", "")
    if #s == 0 or #s > 200 then
        error("nothing to work out", 0)
    end
    local i = 1

    local function peek(n: number?): string
        return string.sub(s, i, i + (n or 1) - 1)
    end

    local sum

    local function atom(): number
        local num = string.match(s, "^%d*%.?%d+[eE][%+%-]?%d+", i) or string.match(s, "^%d+%.?%d*", i) or string.match(s, "^%.%d+", i)
        if num then
            i += #num
            return tonumber(num) or error("not a number: " .. num, 0)
        end
        if peek() == "(" then
            i += 1
            local v = sum()
            if peek() ~= ")" then
                error("a bracket is not closed", 0)
            end
            i += 1
            return v
        end
        local name = string.match(s, "^[%a_]+", i) or (peek(2) == "π" and "π")
        if name then
            i += #name
            if CONSTANTS[name] then
                return CONSTANTS[name]
            end
            local f = FUNCTIONS[name]
            if not f then
                error("no function called " .. name, 0)
            end
            if peek() ~= "(" then
                error(name .. " needs a bracket", 0)
            end
            i += 1
            local v = sum()
            if peek() ~= ")" then
                error("a bracket is not closed", 0)
            end
            i += 1
            return f(v)
        end
        error("unexpected " .. (if peek() == "" then "end" else "'" .. peek() .. "'"), 0)
    end

    local power

    local function unary(): number
        if peek() == "-" then
            i += 1
            return -unary()
        elseif peek() == "+" then
            i += 1
            return unary()
        end
        return power()
    end

    function power(): number
        local base = atom()
        if peek(2) == "**" then
            i += 2
            return base ^ unary()
        elseif peek() == "^" then
            i += 1
            return base ^ unary()
        end
        return base
    end

    -- A term, and whether it ended in a bare "%" (a share of what it is
    -- added to: 80 + 15% is 92).
    local function term(): (number, boolean)
        local v = unary()
        while true do
            local c = peek()
            if c == "*" then
                i += 1
                v *= unary()
            elseif c == "/" then
                i += 1
                local d = unary()
                if d == 0 then
                    error("division by zero", 0)
                end
                v /= d
            elseif c == "%" then
                i += 1
                -- "15%" alone, or "15% * 80" ("15 % of 80"), is a share.
                local nxt = peek()
                if nxt == "" or nxt == ")" or nxt == "+" or nxt == "-" then
                    return v / 100, true
                else
                    v = v / 100 * unary()
                end
            elseif c == "(" or string.match(c, "[%a]") then
                -- 2(3 + 4), 2pi
                v *= unary()
            else
                return v, false
            end
        end
    end

    function sum(): number
        local v = term()
        while true do
            local c = peek()
            if c == "+" or c == "-" then
                i += 1
                local t, share = term()
                if share then
                    t *= v
                end
                v = if c == "+" then v + t else v - t
            else
                return v
            end
        end
    end

    local v = sum()
    if i <= #s then
        error("unexpected '" .. peek() .. "'", 0)
    end
    return v
end
