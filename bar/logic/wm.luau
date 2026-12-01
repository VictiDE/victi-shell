-- The window manager's state for this bar's monitor, and what the bar asks
-- of it.
--
-- The supervisor reads metator's socket and sends this monitor's share of it
-- as one JSON text, `wm.state`:
--
--   { "workspaces": [ { "n": 1, "active": true, "occupied": true, "urgent": false }, … ],
--     "focus": { "title": "~", "app_id": "foot" } or null,   -- only if it is on this monitor
--     "mode": "scrolling" | "tiling" | "stacking" }
--
-- and sets `wm.present` while metator answers. Requests go back as
-- "SEQ wm ACTION ARGS…" in `shell.req`; the supervisor sends them to
-- metator as `action ACTION ARGS…`, after giving this monitor the focus.

-- Each mode in words, and where a press (toggle-mode, Super+Space) goes.
local MODE_TIPS = {
    scrolling = "Scrolling. Click for tiling",
    tiling = "Tiling. Click for stacking",
    stacking = "Stacking. Click for scrolling",
}

return function(shell)
    local list = {}

    local function apply(raw)
        if raw == nil or raw == "" then
            return
        end
        local ok, state = pcall(json.decode, raw)
        if not ok or type(state) ~= "table" then
            log("wm.state is not JSON:", raw)
            return
        end
        list = {}
        local at = 0
        for i, w in ipairs(state.workspaces or {}) do
            list[#list + 1] = { n = w.n or i, active = w.active == true, occupied = w.occupied == true, urgent = w.urgent == true }
            if w.active then
                at = i - 1
            end
        end
        model.ws = list
        fact["ws.at"] = at
        local focus = state.focus
        if type(focus) == "table" then
            text["wm.app_id"] = focus.app_id or ""
            text["wm.title"] = focus.title or ""
            fact["wm.has_focus"] = (focus.title or "") ~= "" or (focus.app_id or "") ~= ""
        else
            text["wm.app_id"] = ""
            text["wm.title"] = ""
            fact["wm.has_focus"] = false
        end
        local tip = MODE_TIPS[state.mode]
        if tip ~= nil then
            fact["wm.mode"] = state.mode
            text["wm.mode_tip"] = tip
        end
    end

    on("text:wm.state", apply)
    apply(text["wm.state"])

    function shell.go_workspace(k)
        local w = list[k + 1]
        if w then
            shell.request("wm", "focus-workspace", w.n)
        end
    end

    on("ws_go", function(k)
        shell.go_workspace(k)
    end)

    -- The wheel: up is the workspace above. A burst of notches is one step
    -- per notch, but no faster than the window manager can show them.
    local resting = false
    on("ws_scroll", function(notches)
        if resting then
            return
        end
        resting = true
        after(120, function()
            resting = false
        end)
        if notches > 0 then
            shell.request("wm", "switch-workspace-up")
        elseif notches < 0 then
            shell.request("wm", "switch-workspace-down")
        end
    end)

    on("mode_toggle", function()
        shell.request("wm", "toggle-mode")
    end)
end
