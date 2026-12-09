-- Hands the launcher's orders to the panel of an output: that panel opens
-- (or closes) its application menu.

local function tell(output, what)
    if output == nil or output == "" then
        log("no output to open the menu on")
        return
    end
    local ok, e = pcall(sys.call, "say", "victi-bar-" .. output, "emit " .. what)
    if not ok then
        log("the panel of", output, "did not take it:", e)
    end
end

on("toggle", function()
    tell(text["out.current"], "menu_toggle")
end)
on("open", function()
    tell(text["out.current"], "menu_open")
end)
on("close", function()
    tell(text["out.current"], "menu_close")
end)
on("toggle_here", function()
    tell(text["out.here"], "menu_toggle")
end)
on("open_here", function()
    tell(text["out.here"], "menu_open")
end)
