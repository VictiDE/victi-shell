-- Which desktop entry a running program is, and which running programs are
-- one item of the dock. Pure: no globals of the scene's, so the
-- supervisor's tests load it on its own (supervisor/tests/dock_programs.rs).
--
-- The supervisor lists one program per app id (`dock.wm`). A program may
-- show windows under more than one app id: a launcher window and a main
-- window, an X11 window whose class is the entry's StartupWMClass beside a
-- Wayland one named after the desktop id, the same id in another case. They
-- are one item when their app ids lead to the same desktop entry: by the
-- entry's id, its StartupWMClass, the id's last part (`org.mozilla.firefox`
-- for `firefox`), each without regard to case; app ids with no entry are one
-- item when they are the same but for case.

local M = {}

local function lower(s)
    return string.lower(s or "")
end

local function last_part(id)
    return string.match(id, "([^%.]+)$") or id
end

-- The applications (scaena's `apps`: records with `id`, `wmclass`, …)
-- indexed for `entry_of`.
function M.index(list)
    local idx = { by_id = {}, by_class = {}, by_last = {} }
    for _, a in ipairs(list or {}) do
        local id = lower(a.id)
        if id ~= "" then
            idx.by_id[id] = idx.by_id[id] or a
            local l = last_part(id)
            idx.by_last[l] = idx.by_last[l] or a
        end
        local c = lower(a.wmclass)
        if c ~= "" then
            idx.by_class[c] = idx.by_class[c] or a
        end
    end
    return idx
end

-- The desktop entry of a running program's app id, or nil.
function M.entry_of(idx, app_id)
    local l = lower(app_id)
    if l == "" then
        return nil
    end
    return idx.by_id[l] or idx.by_class[l] or idx.by_last[l] or idx.by_last[last_part(l)]
end

-- The entry of a desktop id (a kept program's), or nil (not installed).
function M.entry_by_id(idx, id)
    return idx.by_id[lower(id)]
end

-- The supervisor's programs (`{app_id, n, focused, minimized}`, in the order
-- they first appeared) as the dock's running items, in the order the first
-- of each appeared: `{key, entry, app_ids, n, focused, minimized}`, `key`
-- being "desktop:ID" (lower case) or "app:ID" for one without an entry.
function M.group(idx, programs)
    local out, at = {}, {}
    for _, p in ipairs(programs or {}) do
        local app = p.app_id or ""
        local e = M.entry_of(idx, app)
        local key = e and ("desktop:" .. lower(e.id)) or ("app:" .. lower(app))
        local g = at[key]
        if g == nil then
            g = { key = key, entry = e, app_ids = {}, n = 0, focused = false, minimized = 0 }
            at[key] = g
            out[#out + 1] = g
        end
        g.app_ids[#g.app_ids + 1] = app
        g.n += p.n or 0
        g.focused = g.focused or p.focused == true
        g.minimized += p.minimized or 0
    end
    return out
end

-- Whether a kept desktop id is that running item: its entry's id, or one of
-- its app ids, or the kept entry's StartupWMClass is one of them (any case).
local function is_kept_as(idx, id, g)
    local l = lower(id)
    if g.entry ~= nil and lower(g.entry.id) == l then
        return true
    end
    local kept = M.entry_by_id(idx, id)
    local class = kept and lower(kept.wmclass) or ""
    for _, a in ipairs(g.app_ids) do
        local la = lower(a)
        if la == l or (class ~= "" and la == class) then
            return true
        end
    end
    return false
end

-- Which running item each kept id is: a table from the kept id in lower
-- case to its item, and the set of items taken (each item is one kept id at
-- most, the first in the kept order; each kept id one item, the first to
-- appear).
function M.match_pinned(idx, groups, pinned)
    local running_of, taken = {}, {}
    for _, id in ipairs(pinned or {}) do
        local l = lower(id)
        if running_of[l] == nil then
            for _, g in ipairs(groups) do
                if not taken[g] and is_kept_as(idx, id, g) then
                    running_of[l] = g
                    taken[g] = true
                    break
                end
            end
        end
    end
    return running_of, taken
end

return M
