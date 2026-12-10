-- Window switcher: the open windows as small live pictures in a popup
-- hung from the bar; choosing one focuses it. The pictures are the
-- shell's (window thumbnails): this plugin places them by window id and
-- never has a pixel. A password manager's window, a password prompt and
-- whatever a rule marks secret come as a blank plate with the app's icon.
-- Nothing runs while the popup is closed: the windows are watched only
-- while it is open.

local kit = victi.kit

local windows = {}
local open = false
local watching = false

local function draw()
    if not open then
        return
    end
    local blocks = {}
    for _, w in ipairs(windows) do
        if #blocks >= 8 then
            break -- at most 8 thumbnails a popup
        end
        local label = (w.title ~= nil and w.title ~= "") and w.title or w.app_id
        blocks[#blocks + 1] = kit.thumbnail({ window = w.id, label = label, id = "go" })
    end
    if #blocks == 0 then
        blocks[1] = kit.icon({ name = "squares-four", label = "No windows are open", tone = "muted" })
    elseif #windows > 8 then
        blocks[#blocks + 1] = kit.text({ text = string.format("%d more", #windows - 8), style = "caption" })
    end
    victi.popup(blocks)
end

victi.indicator({ icon = "squares-four", tooltip = "Window switcher" })
victi.popup({ kit.icon({ name = "squares-four", label = "Windows", tone = "muted" }) })

victi.on("open", function(what)
    if what ~= "popup" then
        return
    end
    open = true
    if not watching then
        watching = true
        victi.system.watch("windows", function(list)
            windows = list or {}
            draw()
        end)
    end
    draw()
end)

victi.on("close", function(what)
    if what == "popup" then
        open = false
    end
end)

victi.on("action", function(id, window)
    if id == "go" and window then
        victi.system.set("windows", { window = window, action = "focus" })
    end
end)
