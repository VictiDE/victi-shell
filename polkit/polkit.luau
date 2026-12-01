-- The polkit dialog's logic: the state (logic/dialog.luau) fed with what
-- scaena's `polkit` service and the supervisor say, and the answer's way
-- from the field to polkit's helper and nowhere else. What is typed is not
-- kept, not logged, not said to the supervisor: it is read from the field
-- once, handed to `polkit.answer`, and the field is emptied.

local dialog = require("logic/dialog")
local s = dialog.new()
-- Whether PAM's question hides what is typed (the hidden field) or not (the plain one).
local secret = true

local function clear()
    text.answer = ""
    text.reply = ""
end

local function apply(fx)
    for _, f in ipairs(fx) do
        if f == "clear" then
            clear()
        elseif f == "open" then
            -- Where the person is, as it opens; while shown it stays there.
            text["polkit.where"] = text["out.current"]
        elseif f == "shake" then
            emit("shake")
        elseif f == "focus" then
            emit("focus_field")
        end
    end
    fact.nth = s.nth
    fact.shown = s.shown
    fact["agent.ready"] = s.ready
    fact["agent.held"] = s.held
    fact["agent.shown"] = s.shown
end

sys.watch("polkit", function(v)
    secret = v.secret ~= false
    apply(dialog.heard(s, v))
end)

on("fact:session.locked", function()
    apply(dialog.lock(s, fact["session.locked"] == true))
end)

on("send", function()
    local go, fx = dialog.send(s)
    if go then
        local typed = if secret then text.answer else text.reply
        -- An error here says only that nothing was being asked any more; it
        -- is not printed, so nothing near what was typed reaches a log.
        pcall(sys.call, "polkit.answer", typed)
        typed = nil
    end
    apply(fx)
end)

on("dismiss", function()
    local go, fx = dialog.cancel(s)
    apply(fx)
    if go then
        pcall(sys.call, "polkit.cancel")
    end
end)
