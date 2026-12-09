--!strict
-- Centred master: the main windows in a column in the middle, the others
-- split between a column on each side (the first on the right). Grow and
-- shrink (or a Super + right drag) change how wide the middle is; more and
-- fewer masters how many it holds. Its options are read when a workspace
-- starts using it.

local opts = metator.options or {}
local RATIO = math.clamp((tonumber(opts.ratio) or 50) / 100, 0.2, 0.8)
local MASTERS = math.clamp(math.floor(tonumber(opts.masters) or 1), 1, 4)
local FILL = opts.single == "fill"

metator.layout("centred-master", {
	state = { ratio = RATIO, masters = MASTERS },
	arrange = function(ctx)
		local a, n = ctx.area, ctx.count
		local m = math.clamp(math.floor(ctx.state.masters or MASTERS), 0, n)
		local ratio = math.clamp(ctx.state.ratio or RATIO, 0.1, 0.9)
		local out = {}
		local function column(x: number, w: number, first: number, last: number)
			local k = last - first + 1
			for i = first, last do
				out[i] = { x = x, y = a.y + a.h / k * (i - first), w = w, h = a.h / k }
			end
		end
		if n == 1 and not FILL then
			-- Alone: in the middle column, the sides left empty.
			local mw = a.w * ratio
			column(a.x + (a.w - mw) / 2, mw, 1, 1)
			return out
		end
		if m == 0 or m == n then
			for i = 1, n do
				out[i] = { x = a.x + a.w / n * (i - 1), y = a.y, w = a.w / n, h = a.h }
			end
			return out
		end
		local mw = a.w * ratio
		local rest = n - m
		if rest == 1 then
			column(a.x, mw, 1, m)
			column(a.x + mw, a.w - mw, n, n)
			return out
		end
		local side = (a.w - mw) / 2
		column(a.x + side, mw, 1, m)
		local right = math.ceil(rest / 2)
		column(a.x + side + mw, side, m + 1, m + right)
		column(a.x, side, m + right + 1, n)
		return out
	end,
	resize = function(ctx, axis, delta)
		if axis ~= "width" then
			return nil
		end
		local state = table.clone(ctx.state)
		local master = ctx.active ~= nil and ctx.active <= (state.masters or MASTERS)
		state.ratio = math.clamp((state.ratio or RATIO) + (if master then delta else -delta), 0.1, 0.9)
		return { state = state }
	end,
	fallback = "master-stack",
})
