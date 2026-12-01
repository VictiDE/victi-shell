-- The network and Bluetooth dialog's logic: the answer's way from the field
-- to NetworkManager (or BlueZ) and nowhere else. What is typed is not kept,
-- not logged, not said to anyone: it is read from the field once, handed to
-- `netagent.answer`, and the field is emptied. It is emptied too whenever the
-- question changes or ends, is asked again, and when the session locks.

local asked = 0 -- the NetworkManager question shown (its id), 0 for none
local again = false
local paired = 0 -- the Bluetooth question shown (its pairing_id)
local kind = "none"

local function clear()
    text.secret = ""
    text.identity = ""
    text.code = ""
end

local function place()
    -- Where the person is, as it opens; while shown it stays there.
    text["netagent.where"] = text["out.current"]
end

-- This scene is BlueZ's default agent for as long as it runs (and has the
-- Bluetooth role: the supervisor leaves `bluetooth` out of its permissions
-- while blueman-applet holds it, and the call fails): a device that pairs
-- by itself, or wants a service, asks here. scaena registers it again
-- whenever bluetoothd comes back; asked again when bluetoothd first runs.
local function be_default_agent()
    local ok = pcall(sys.call, "bluetooth.agent", true)
    fact["agent.bluetooth"] = ok
end
be_default_agent()

-- Without the network role (no `netagent` permission) the watch fails and
-- nothing is ever asked.
pcall(sys.watch, "netagent", function(v)
    fact["agent.network"] = v.ready == true
    local id = if v.asking then v.id else 0
    if id ~= asked then
        clear()
        if id ~= 0 and paired == 0 then
            place()
        end
        asked = id
        again = v.again == true
        if id ~= 0 then
            emit("focus_field")
        end
    elseif v.again == true and not again then
        clear()
        again = true
        emit("shake")
        emit("focus_field")
    end
end)

local running = false
pcall(sys.watch, "bluetooth", function(v)
    if v.running == true and not running and fact["agent.bluetooth"] ~= true then
        be_default_agent()
    end
    running = v.running == true
    local id = v.pairing_id or 0
    if v.pairing == nil or v.pairing == "none" then
        id = 0
    end
    if id ~= paired then
        text.code = ""
        if id ~= 0 and asked == 0 then
            place()
        end
        paired = id
        kind = v.pairing or "none"
        if id ~= 0 then
            emit("focus_field")
        end
    end
end)

on("fact:session.locked", function()
    if fact["session.locked"] == true then
        clear()
    end
end)

on("send", function()
    if asked ~= 0 then
        local s = text.secret
        local i = text.identity
        clear()
        if s == "" then
            return
        end
        -- An error says only that nothing is being asked any more; it is
        -- not printed, so nothing near what was typed reaches a log.
        if i ~= "" then
            pcall(sys.call, "netagent.answer", asked, s, i)
        else
            pcall(sys.call, "netagent.answer", asked, s)
        end
        s = nil
        i = nil
    elseif paired ~= 0 then
        if kind == "pin" or kind == "passkey" then
            local c = text.code
            text.code = ""
            pcall(sys.call, "bluetooth.answer", paired, c)
        else
            pcall(sys.call, "bluetooth.confirm", paired)
        end
    end
end)

on("dismiss", function()
    clear()
    if asked ~= 0 then
        pcall(sys.call, "netagent.cancel", asked)
    elseif paired ~= 0 then
        pcall(sys.call, "bluetooth.cancel", paired)
    end
end)
