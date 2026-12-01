-- The polkit dialog's state: what to show, and what to do with what is
-- typed. Pure: no globals of the scene's, so the supervisor's tests load it
-- on its own (supervisor/tests/polkit_dialog.rs) and drive it as scaena's
-- `polkit` service and the lock would.
--
-- scaena's service attends one request at a time and keeps the others
-- waiting in the order they came; it says nothing of them until their turn.
-- A request's first word has an empty prompt (PAM has not asked yet) and its
-- own message and action; within a request the prompt never empties again,
-- so a new request is told from the same one asked again. `nth` counts the
-- requests shown in a row, for "Request 2"; how many still wait the service
-- does not say.
--
-- Each call returns the effects for the scene, in order:
--   "clear"  empty the field (what was typed goes nowhere)
--   "shake"  the last answer was wrong
--   "focus"  an answer is asked for: the field takes the keyboard
--   "open"   the dialog appears (it chooses its output now)
--   "close"  the dialog goes

local M = {}

function M.new()
    return {
        pending = false, -- polkit has a request for this session's agent
        asking = false, -- an answer is awaited
        wrong = false, -- the last answer was not it
        locked = false, -- the session is locked
        shown = false, -- pending and not locked
        ready = false, -- this scene is the session's agent
        held = false, -- a request waits for the unlock
        nth = 0, -- the request's place in the run shown in a row
        prompt = "",
        action = "",
        message = "",
    }
end

local function add(fx, what)
    for _, f in ipairs(fx) do
        if f == what then
            return
        end
    end
    fx[#fx + 1] = what
end

-- What follows from pending and locked: shown or not, held or not.
local function settle(s, fx)
    local shown = s.pending and not s.locked
    if shown ~= s.shown then
        s.shown = shown
        if shown then
            add(fx, "open")
            if s.asking then
                add(fx, "focus")
            end
        else
            add(fx, "clear")
            add(fx, "close")
        end
    end
    s.held = s.pending and s.locked
    return fx
end

-- What the service said (its whole value: ready, pending, asking, message,
-- action, user, prompt, secret, info, error).
function M.heard(s, v)
    local fx = {}
    s.ready = v.ready == true
    local was = s.pending
    local pending = v.pending == true
    if pending then
        local prompt = v.prompt or ""
        local action = v.action or ""
        local message = v.message or ""
        local new = not was
            or (prompt == "" and s.prompt ~= "")
            or action ~= s.action
            or message ~= s.message
        if new then
            s.nth = was and s.nth + 1 or 1
            s.wrong = false
            s.asking = false
            add(fx, "clear")
        end
        s.prompt, s.action, s.message = prompt, action, message
        local wrong = v.error == "wrong"
        if wrong and not s.wrong then
            add(fx, "clear")
            add(fx, "shake")
        end
        s.wrong = wrong
        local asking = v.asking == true
        if asking and not s.asking and s.shown then
            add(fx, "focus")
        end
        s.asking = asking
    else
        if was then
            add(fx, "clear")
        end
        s.nth, s.asking, s.wrong = 0, false, false
        s.prompt, s.action, s.message = "", "", ""
    end
    s.pending = pending
    return settle(s, fx)
end

-- The session locked or unlocked (victi-lock, through the supervisor).
function M.lock(s, locked)
    local fx = {}
    if locked and not s.locked then
        add(fx, "clear")
    end
    s.locked = locked == true
    return settle(s, fx)
end

-- Enter or Authenticate: whether what was typed goes to polkit. Only while
-- the dialog is shown and an answer is asked for, once per question; the
-- field is emptied either way.
function M.send(s)
    local go = s.shown and s.asking
    if go then
        s.asking = false
    end
    return go, { "clear" }
end

-- Escape or Cancel: whether to tell polkit the request is given up. Only
-- what is shown can be cancelled; the field is emptied either way.
function M.cancel(s)
    return s.shown, { "clear" }
end

return M
