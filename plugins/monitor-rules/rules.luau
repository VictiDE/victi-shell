--!strict
-- Monitor rules: programs' windows on the monitor named for them, when it
-- is connected (new windows by a rule; open ones moved as it is connected),
-- and each named monitor's workspaces in the layout named for it.

local opts = metator.options or {}

-- "a = b" lines into a list of { a, b }, the malformed ones logged.
local function pairs_of(lines: any, what: string): { { string } }
	local out = {}
	for _, l in ipairs(if type(lines) == "table" then lines else {}) do
		local a, b = string.match(tostring(l), "^%s*(%S+)%s*=%s*(%S+)%s*$")
		if a and b then
			table.insert(out, { a, b })
		elseif string.match(tostring(l), "%S") then
			print("monitor-rules: not \"" .. what .. " = …\": " .. tostring(l))
		end
	end
	return out
end

local WINDOWS = pairs_of(opts.windows, "program")
local LAYOUTS = pairs_of(opts.layouts, "monitor")
local MOVE_OPEN = opts.move_open ~= false

local function connected(name: string): boolean
	for _, o in ipairs(metator.outputs()) do
		if o.name == name then
			return true
		end
	end
	return false
end

local function output_for(app_id: string?): string?
	if app_id == nil then
		return nil
	end
	for _, p in ipairs(WINDOWS) do
		if metator.matches(p[1], app_id) and connected(p[2]) then
			return p[2]
		end
	end
	return nil
end

-- New windows: to their monitor when it is there.
if #WINDOWS > 0 then
	metator.rule(function(win)
		local o = output_for(win.app_id)
		if o then
			return { output = o }
		end
		return nil
	end)
end

-- A monitor's workspaces: the layout named for it.
local function lay_out(output: string)
	for _, p in ipairs(LAYOUTS) do
		if p[1] == output then
			for _, ws in ipairs(metator.workspaces(output)) do
				if ws.layout ~= p[2] then
					metator.set_layout(p[2], { id = ws.id })
				end
			end
		end
	end
end

-- A monitor connected: its layouts, and the open windows that belong on it.
local function arrived(output: string)
	lay_out(output)
	if not MOVE_OPEN then
		return
	end
	for _, w in ipairs(metator.windows()) do
		local o = output_for(w.app_id)
		if o == output and w.output ~= output then
			local shown = nil
			for _, ws in ipairs(metator.workspaces(output)) do
				if ws.shown then
					shown = ws
				end
			end
			if shown then
				metator.move_to_workspace(w.id, { id = shown.id }, output)
			end
		end
	end
end

metator.on("output-added", function(ev)
	if ev.output then
		arrived(ev.output.name)
	end
end)

-- A workspace that appears on a named monitor gets its layout too.
metator.on("workspace-changed", function(ev)
	if ev.output then
		lay_out(ev.output.name)
	end
end)

-- At load (and after a change of the options): the monitors there now.
metator.after(10, function()
	for _, o in ipairs(metator.outputs()) do
		arrived(o.name)
	end
end)
