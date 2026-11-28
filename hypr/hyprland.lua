hl.monitor({
    output   = "DP-1",
    mode     = "1920x1080@180",
    position = "auto",
    scale    = 1,
})

local terminal    = "kitty"
local fileManager = "dolphin"
local menu = os.getenv("HOME") .. "/.config/hypr/launcher.sh"
local themeSwitch = os.getenv("HOME") .. "/.config/hypr/theme-switch/theme_switch.py"

local themeColors = {
    border_active   = "rgba(d090ffee)",
    border_gradient = "rgba(9b59ffee)",
    border_inactive = "rgba(595959aa)",
    blur            = "on",
    opacity         = "0.8",
}
local themeColorsLoaded, loadedThemeColors = pcall(dofile, os.getenv("HOME") .. "/.config/hypr/colors.lua")
if themeColorsLoaded and type(loadedThemeColors) == "table" then
    for key, value in pairs(loadedThemeColors) do
        themeColors[key] = value
    end
end

hl.on("hyprland.start", function ()
    hl.exec_cmd("waybar")
    hl.exec_cmd(os.getenv("HOME") .. "/.config/waybar/visualizer.py")
    hl.exec_cmd("mako")
    hl.exec_cmd(os.getenv("HOME") .. "/.config/hypr/spotify-tray/spotify_tray.py")
    hl.exec_cmd(themeSwitch .. " --restore")
    hl.exec_cmd(os.getenv("HOME") .. "/.config/hypr/window-switcher/ui_daemon.py")
    hl.exec_cmd("pw-play " .. os.getenv("HOME") .. "/.config/hypr/sounds/login.mp3")
    hl.exec_cmd(os.getenv("HOME") .. "/.config/hypr/brave-video/brave_video.py")
    hl.exec_cmd("/usr/lib/polkit-kde-authentication-agent-1")
    hl.exec_cmd("wl-clip-persist --clipboard regular")
    hl.exec_cmd("wl-paste --watch cliphist -max-items 100 store")
    hl.exec_cmd("hypridle")
end)

hl.env("XCURSOR_SIZE", "24")
hl.env("HYPRCURSOR_SIZE", "24")
hl.env("QT_QPA_PLATFORMTHEME", "qt6ct")

hl.config({
    general = {
        gaps_in  = 5,
        gaps_out = 20,

        border_size = 2,

        col = {
            active_border   = { colors = { themeColors.border_active, themeColors.border_gradient }, angle = 45 },
            inactive_border = themeColors.border_inactive,
        },

        resize_on_border = false,

        allow_tearing = false,

        layout = "dwindle",
    },

    decoration = {
        rounding       = 10,
        rounding_power = 2,

        active_opacity   = 1.0,
        inactive_opacity = 1.0,

        shadow = {
            enabled      = true,
            range        = 4,
            render_power = 3,
            color        = 0xee1a1a1a,
        },

        blur = {
            enabled   = themeColors.blur ~= "off",
            size      = 3,
            passes    = 3,
            vibrancy  = 0.1696,
        },
    },

    animations = {
        enabled = true,
    },
})

hl.curve("easeOutQuint",   { type = "bezier", points = { {0.23, 1},    {0.32, 1}    } })
hl.curve("easeInOutCubic", { type = "bezier", points = { {0.65, 0.05}, {0.36, 1}    } })
hl.curve("linear",         { type = "bezier", points = { {0, 0},       {1, 1}       } })
hl.curve("almostLinear",   { type = "bezier", points = { {0.5, 0.5},   {0.75, 1}    } })
hl.curve("quick",          { type = "bezier", points = { {0.15, 0},    {0.1, 1}     } })

hl.curve("easy",           { type = "spring", mass = 1, stiffness = 238.1191, dampening = 24.21279333 })

hl.animation({ leaf = "global",        enabled = true,  speed = 10,   bezier = "default" })
hl.animation({ leaf = "border",        enabled = true,  speed = 5.39, bezier = "easeOutQuint" })
hl.animation({ leaf = "windows",       enabled = true,  speed = 4.79, spring = "easy" })
hl.animation({ leaf = "windowsIn",     enabled = true,  speed = 4.1,  spring = "easy",         style = "popin 87%" })
hl.animation({ leaf = "windowsOut",    enabled = true,  speed = 1.49, bezier = "linear",       style = "popin 87%" })
hl.animation({ leaf = "fadeIn",        enabled = true,  speed = 1.73, bezier = "almostLinear" })
hl.animation({ leaf = "fadeOut",       enabled = true,  speed = 1.46, bezier = "almostLinear" })
hl.animation({ leaf = "fade",          enabled = true,  speed = 3.03, bezier = "quick" })
hl.animation({ leaf = "layers",        enabled = true,  speed = 3.81, bezier = "easeOutQuint" })
hl.animation({ leaf = "layersIn",      enabled = true,  speed = 4,    bezier = "easeOutQuint", style = "fade" })
hl.animation({ leaf = "layersOut",     enabled = true,  speed = 1.5,  bezier = "linear",       style = "fade" })
hl.animation({ leaf = "fadeLayersIn",  enabled = true,  speed = 1.79, bezier = "almostLinear" })
hl.animation({ leaf = "fadeLayersOut", enabled = true,  speed = 1.39, bezier = "almostLinear" })
hl.animation({ leaf = "workspaces",    enabled = true,  speed = 1.94, bezier = "almostLinear", style = "fade" })
hl.animation({ leaf = "workspacesIn",  enabled = true,  speed = 1.21, bezier = "almostLinear", style = "fade" })
hl.animation({ leaf = "workspacesOut", enabled = true,  speed = 1.94, bezier = "almostLinear", style = "fade" })
hl.animation({ leaf = "zoomFactor",    enabled = true,  speed = 7,    bezier = "quick" })

hl.config({
    dwindle = {
        preserve_split = true,
    },
})

hl.config({
    master = {
        new_status = "master",
    },
})

hl.config({
    scrolling = {
        fullscreen_on_one_column = true,
    },
})

hl.config({
    misc = {
        force_default_wallpaper = 0,
        disable_hyprland_logo   = true,
        vrr                     = 1,  -- adaptive sync always on (DP-1: 48-180 Hz)
    },
})

hl.config({
    input = {
        kb_layout  = "fr",
        kb_variant = "",
        kb_model   = "",
        kb_options = "",
        kb_rules   = "",

        follow_mouse = 1,

        sensitivity = 0,

        touchpad = {
            natural_scroll = false,
        },
    },
})

hl.gesture({
    fingers = 3,
    direction = "horizontal",
    action = "workspace"
})

hl.device({
    name        = "epic-mouse-v1",
    sensitivity = -0.5,
})

local mainMod = "SUPER"

hl.bind(mainMod .. " + Q", hl.dsp.exec_cmd(terminal))
local closeWindowBind = hl.bind(mainMod .. " + C", hl.dsp.window.close())
hl.bind("ALT + F4", hl.dsp.window.close())
hl.bind(mainMod .. " + M", hl.dsp.exec_cmd("command -v hyprshutdown >/dev/null 2>&1 && hyprshutdown || hyprctl dispatch 'hl.dsp.exit()'"))
hl.bind(mainMod .. " + E", hl.dsp.exec_cmd(fileManager))
hl.bind(mainMod .. " + V",         hl.dsp.exec_cmd(os.getenv("HOME") .. "/.config/hypr/clipboard/clipboard_menu.py"))
hl.bind(mainMod .. " + SHIFT + V", hl.dsp.window.float({ action = "toggle" }))
hl.bind(mainMod .. " + R", hl.dsp.exec_cmd(menu))
hl.bind(mainMod .. " + TAB", hl.dsp.exec_cmd(themeSwitch .. " --menu"))
hl.bind(mainMod .. " + L", hl.dsp.exec_cmd(os.getenv("HOME") .. "/.config/hypr/lock/lock.sh"))
hl.bind(mainMod .. " + Escape", hl.dsp.exec_cmd(os.getenv("HOME") .. "/.config/hypr/power-menu/power_menu.py"))
hl.bind(mainMod .. " + I", hl.dsp.exec_cmd(os.getenv("HOME") .. "/.config/hypr/rice-settings/rice_settings.py"))
hl.bind(mainMod .. " + P", hl.dsp.window.pseudo())
hl.bind(mainMod .. " + J", hl.dsp.layout("togglesplit"))
local function ToggleFullscreen()
    local active = hl.get_active_window()
    local leaving = active and active.fullscreen > 0 and active.class ~= "kitty"
    hl.dispatch(hl.dsp.window.fullscreen())
    if leaving then
        hl.exec_cmd("pw-play " .. os.getenv("HOME") .. "/.config/hypr/sounds/app-close.mp3")
    end
end
hl.bind(mainMod .. " + F", ToggleFullscreen)
hl.bind(mainMod .. " + N",         hl.dsp.window.move({ workspace = "special:minimized", follow = false }))
hl.bind(mainMod .. " + SHIFT + N", hl.dsp.workspace.toggle_special("minimized"))

function WorkspaceEdgeDrop(side, address)
    return function()
        local dropped = nil
        for _, w in ipairs(hl.get_windows()) do
            if w.address == address then
                dropped = w
                break
            end
        end
        if not dropped or not dropped.workspace or dropped.workspace.id < 1 then
            return
        end
        local current = dropped.workspace.id
        local ids, used = {}, {}
        for _, ws in ipairs(hl.get_workspaces()) do
            if ws.id > 0 then
                table.insert(ids, ws.id)
                used[ws.id] = true
            end
        end
        table.sort(ids)
        local target = nil
        if side == "right" then
            for _, id in ipairs(ids) do
                if id > current then
                    target = id
                    break
                end
            end
        else
            for i = #ids, 1, -1 do
                if ids[i] < current then
                    target = ids[i]
                    break
                end
            end
        end
        if not target then
            if dropped.workspace.windows < 2 then
                return
            end
            if side == "left" then
                for id = current - 1, 1, -1 do
                    if not used[id] then
                        target = id
                        break
                    end
                end
            end
            target = target or ids[#ids] + 1
        end
        hl.dispatch(hl.dsp.window.move({ workspace = target, window = "address:" .. address, follow = false }))
    end
end
hl.bind("CTRL + Tab",         hl.dsp.focus({ workspace = "e+1" }))
hl.bind("CTRL + SHIFT + Tab", hl.dsp.focus({ workspace = "e-1" }))

local fullscreenKeycode = 95
local fullscreenPending  = false
hl.bind("F11", function() fullscreenPending = true end)

local showDesktopState = nil
local showDesktopMuted = false
function ShowDesktopRestoreAnimations()
    hl.config({ animations = { enabled = true } })
    showDesktopMuted = false
end
function ShowDesktopToggle()
    showDesktopMuted = true
    hl.config({ animations = { enabled = false } })
    hl.exec_cmd("sleep 0.15; hyprctl dispatch ShowDesktopRestoreAnimations")
    local hidden = hl.get_windows({ workspace = "special:desktop" })
    if #hidden > 0 then
        local target = (showDesktopState and showDesktopState.workspace) or hl.get_active_workspace().name
        for _, w in ipairs(hidden) do
            hl.dispatch(hl.dsp.window.move({ workspace = target, window = "address:" .. w.address, follow = false }))
        end
        if showDesktopState and showDesktopState.focused then
            hl.dispatch(hl.dsp.focus({ window = "address:" .. showDesktopState.focused }))
        end
        showDesktopState = nil
    else
        local ws = hl.get_active_workspace()
        if not ws then return end
        local active = hl.get_active_window()
        showDesktopState = { workspace = ws.name, focused = active and active.address }
        local windows = ws:get_windows()
        for _, w in ipairs(windows) do
            hl.dispatch(hl.dsp.window.move({ workspace = "special:desktop", window = "address:" .. w.address, follow = false }))
        end
        if #windows > 0 then
            hl.exec_cmd("pw-play " .. os.getenv("HOME") .. "/.config/hypr/sounds/app-close.mp3")
        end
    end
end
hl.bind(mainMod .. " + D", ShowDesktopToggle, { dont_inhibit = true })
hl.on("workspace.special_active", function()
    local special = hl.get_active_special_workspace()
    if not special or special.name ~= "special:desktop" then
        return
    end
    hl.dispatch(hl.dsp.workspace.toggle_special("desktop"))
    if #hl.get_windows({ workspace = "special:desktop" }) > 0 then
        ShowDesktopToggle()
    end
end)

local overviewState = nil
local overviewClickBind = nil
local overviewEscapeBind = nil
local overviewGap = 20

local function overviewGeometry(address)
    for _, w in ipairs(hl.get_windows()) do
        if w.address == address then
            return { x = w.at.x, y = w.at.y, w = w.size.x, h = w.size.y, floating = w.floating }
        end
    end
    return nil
end

local function overviewMoved(a, b)
    if not a or not b then
        return false
    end
    return math.abs(a.x - b.x) > 3 or math.abs(a.y - b.y) > 3 or math.abs(a.w - b.w) > 3 or math.abs(a.h - b.h) > 3
end

local function overviewPlace(address, g)
    local target = "address:" .. address
    hl.dispatch(hl.dsp.window.resize({ x = math.floor(g.w), y = math.floor(g.h), window = target }))
    hl.dispatch(hl.dsp.window.move({ x = math.floor(g.x), y = math.floor(g.y), window = target }))
end

local function overviewSpread(total, sizes, gap)
    local used = 0
    for _, size in ipairs(sizes) do
        used = used + size
    end
    local spacing = gap
    if #sizes > 1 then
        spacing = math.min(gap, (total - used) / (#sizes - 1))
    end
    local start = math.max(0, (total - used - spacing * (#sizes - 1)) / 2)
    return start, spacing
end

local function overviewPack(windows, area, scale)
    local rowList, heights, width = {}, {}, 0
    for _, w in ipairs(windows) do
        local size = w.fixed and w.actual or { w = math.floor(w.actual.w * scale), h = math.floor(w.actual.h * scale) }
        w.target = size
        local row = rowList[#rowList]
        if not row or width + overviewGap + size.w > area.w then
            row = {}
            table.insert(rowList, row)
            table.insert(heights, 0)
            width = -overviewGap
        end
        table.insert(row, w)
        width = width + overviewGap + size.w
        heights[#heights] = math.max(heights[#heights], size.h)
    end
    local total = (#heights - 1) * overviewGap
    for _, height in ipairs(heights) do
        total = total + height
    end
    return rowList, heights, total <= area.h
end

function OverviewArrange()
    local state = overviewState
    if not state then
        return
    end
    local area = state.area
    local placed = {}
    for i, w in ipairs(state.windows) do
        local g = overviewGeometry(w.address)
        if g then
            w.actual = g
            w.order = i
            w.fixed = w.requested and (g.w > w.requested.w + 3 or g.h > w.requested.h + 3)
            table.insert(placed, w)
        end
    end
    table.sort(placed, function(a, b)
        if a.actual.h ~= b.actual.h then
            return a.actual.h > b.actual.h
        end
        return a.order < b.order
    end)
    local rowList, heights, fits
    local scale = 1.0
    while true do
        rowList, heights, fits = overviewPack(placed, area, scale)
        if fits or scale <= 0.3 then
            break
        end
        scale = scale - 0.05
    end
    for _, row in ipairs(rowList) do
        table.sort(row, function(a, b) return a.order < b.order end)
    end
    local top, rowGap = overviewSpread(area.h, heights, overviewGap)
    local y = area.y + top
    for i, row in ipairs(rowList) do
        local widths = {}
        for _, w in ipairs(row) do
            table.insert(widths, w.target.w)
        end
        local left, columnGap = overviewSpread(area.w, widths, overviewGap)
        local x = area.x + left
        for _, w in ipairs(row) do
            overviewPlace(w.address, { x = x, y = y + (heights[i] - w.target.h) / 2, w = w.target.w, h = w.target.h })
            x = x + w.target.w + columnGap
        end
        y = y + heights[i] + rowGap
    end
    hl.exec_cmd("sleep 0.25; hyprctl dispatch OverviewRecord")
end

function OverviewRecord()
    if not overviewState then
        return
    end
    for _, w in ipairs(overviewState.windows) do
        w.shown = overviewGeometry(w.address)
    end
end

function OverviewClose(chosen)
    if not overviewState then
        return
    end
    local state = overviewState
    overviewState = nil
    overviewClickBind:set_enabled(false)
    overviewEscapeBind:set_enabled(false)
    for _, w in ipairs(state.windows) do
        w.arranged = overviewMoved(w.shown, overviewGeometry(w.address))
        hl.dispatch(hl.dsp.window.move({ workspace = w.workspace, window = "address:" .. w.address, follow = false }))
    end
    for _, w in ipairs(hl.get_windows({ workspace = "special:overview" })) do
        hl.dispatch(hl.dsp.window.move({ workspace = state.workspace, window = "address:" .. w.address, follow = false }))
    end
    local special = hl.get_active_special_workspace()
    if special and special.name == "special:overview" then
        hl.dispatch(hl.dsp.workspace.toggle_special("overview"))
    end
    for _, w in ipairs(state.windows) do
        if not w.arranged then
            if w.floating then
                overviewPlace(w.address, w.original)
            else
                local now = overviewGeometry(w.address)
                if now and now.floating then
                    hl.dispatch(hl.dsp.focus({ window = "address:" .. w.address }))
                    hl.dispatch(hl.dsp.window.float({ action = "toggle" }))
                end
            end
            if w.fullscreen > 0 then
                hl.dispatch(hl.dsp.focus({ window = "address:" .. w.address }))
                hl.dispatch(hl.dsp.window.fullscreen({ action = "set" }))
            end
        end
    end
    local target = chosen or state.focused
    if target then
        hl.dispatch(hl.dsp.focus({ window = "address:" .. target }))
    end
end

function OverviewToggle()
    hl.exec_cmd("pw-play " .. os.getenv("HOME") .. "/.config/hypr/sounds/overview.mp3")
    if overviewState then
        OverviewClose(nil)
        return
    end
    local windows = {}
    for _, w in ipairs(hl.get_windows()) do
        if w.mapped and w.workspace and w.workspace.name ~= "special:hidden" then
            table.insert(windows, {
                address = w.address,
                workspace = w.workspace.name,
                fullscreen = w.fullscreen,
                floating = w.floating,
                original = { x = w.at.x, y = w.at.y, w = w.size.x, h = w.size.y },
            })
        end
    end
    if #windows == 0 then
        return
    end
    local active = hl.get_active_window()
    local monitor = hl.get_active_monitor()
    overviewState = { windows = windows, focused = active and active.address, workspace = hl.get_active_workspace().name }

    local reserved = monitor.reserved
    local areaX = monitor.x + reserved.left + overviewGap
    local areaY = monitor.y + reserved.top + overviewGap
    local areaW = monitor.width / monitor.scale - reserved.left - reserved.right - 2 * overviewGap
    local areaH = monitor.height / monitor.scale - reserved.top - reserved.bottom - 2 * overviewGap
    local columns, rows, best = 1, #windows, -1
    for c = 1, #windows do
        local r = math.ceil(#windows / c)
        local w = (areaW - (c - 1) * overviewGap) / c
        local h = (areaH - (r - 1) * overviewGap) / r
        local tile = math.min(w, h * 1.6)
        if tile > best then
            columns, rows, best = c, r, tile
        end
    end
    local cellW = (areaW - (columns - 1) * overviewGap) / columns
    local cellH = (areaH - (rows - 1) * overviewGap) / rows
    overviewState.area = { x = areaX, y = areaY, w = areaW, h = areaH }
    overviewState.rows = rows

    for i, w in ipairs(windows) do
        local target = "address:" .. w.address
        if w.fullscreen > 0 then
            hl.dispatch(hl.dsp.focus({ window = target }))
            hl.dispatch(hl.dsp.window.fullscreen({ action = "unset" }))
        end
        hl.dispatch(hl.dsp.window.move({ workspace = "special:overview", window = target, follow = false }))
        hl.dispatch(hl.dsp.window.float({ action = "set", window = target }))
        local column = (i - 1) % columns
        local row = math.floor((i - 1) / columns)
        w.row = row + 1
        local ratio = math.max(0.75, math.min(1.9, w.original.w / math.max(1, w.original.h)))
        local tileW, tileH = cellW * 0.94, cellW * 0.94 / ratio
        if tileH > cellH * 0.94 then
            tileH = cellH * 0.94
            tileW = tileH * ratio
        end
        w.requested = { w = math.floor(tileW), h = math.floor(tileH) }
        overviewPlace(w.address, {
            x = areaX + column * (cellW + overviewGap) + (cellW - tileW) / 2,
            y = areaY + row * (cellH + overviewGap) + (cellH - tileH) / 2,
            w = tileW,
            h = tileH,
        })
    end
    hl.dispatch(hl.dsp.workspace.toggle_special("overview"))
    hl.exec_cmd("sleep 0.25; hyprctl dispatch OverviewArrange")
    overviewClickBind:set_enabled(true)
    overviewEscapeBind:set_enabled(true)
end

function OverviewPick()
    local picked = hl.get_active_window()
    OverviewClose(picked and picked.address)
end

hl.bind(mainMod .. " + A", OverviewToggle, { dont_inhibit = true })
hl.bind(mainMod .. " + Z", hl.dsp.exec_cmd(os.getenv("HOME") .. "/.config/hypr/snap-layouts/snap_layouts.py"))
overviewClickBind = hl.bind("mouse:272", OverviewPick)
overviewEscapeBind = hl.bind("Escape", function() OverviewClose(nil) end)
overviewClickBind:set_enabled(false)
overviewEscapeBind:set_enabled(false)

hl.config({ binds = { disable_keybind_grabbing = true, drag_center_window = false } })
hl.config({ decoration = { dim_special = 0 } })
hl.config({ decoration = { wobble = { enabled = true, mesh = 20, intensity = 0.15, damping = 14 } } })
hl.bind("ALT + Tab", hl.dsp.exec_cmd(os.getenv("HOME") .. "/.config/hypr/window-switcher/window_switcher.py $(date +%s.%N)"), { non_consuming = true, dont_inhibit = true })
local terminalKeySoundFile       = os.getenv("HOME") .. "/.config/hypr/sounds/keys/terminal-key.wav"
local terminalBackspaceSoundFile = os.getenv("HOME") .. "/.config/hypr/sounds/keys/terminal-backspace.wav"
local terminalKeyRepeat          = os.getenv("HOME") .. "/.config/hypr/terminal-key-repeat.sh"
local backspaceKeycode           = 22
local modifierKeycodes          = { [37] = true, [50] = true, [62] = true, [64] = true, [66] = true, [105] = true, [108] = true, [133] = true, [134] = true }
local shortcutModifierKeycodes  = { [37] = true, [64] = true, [105] = true, [108] = true, [133] = true, [134] = true }
local silentKeycodes            = { [67] = true, [68] = true, [69] = true, [70] = true, [71] = true, [72] = true, [73] = true, [74] = true, [75] = true, [76] = true, [95] = true, [96] = true }
local heldShortcutModifiers     = {}
local repeatingKeycode           = nil
local repeatGeneration           = 0
hl.exec_cmd(terminalKeyRepeat .. " stop-all")
local function stopTerminalKeyRepeat()
    if repeatingKeycode then
        hl.exec_cmd(terminalKeyRepeat .. " stop " .. repeatingKeycode .. " " .. repeatGeneration)
        repeatingKeycode = nil
    end
end
hl.on("input.keyboard.key", function(keycode, _, state)
    if shortcutModifierKeycodes[keycode] then
        heldShortcutModifiers[keycode] = state == 1 or nil
    end
    local typing = not modifierKeycodes[keycode] and not silentKeycodes[keycode] and next(heldShortcutModifiers) == nil
    if state == 1 and typing then
        local active = hl.get_active_window()
        if active and active.class == "kitty" then
            local soundFile = keycode == backspaceKeycode and terminalBackspaceSoundFile or terminalKeySoundFile
            stopTerminalKeyRepeat()
            repeatGeneration = repeatGeneration + 1
            repeatingKeycode = keycode
            hl.exec_cmd(terminalKeyRepeat .. " start " .. keycode .. " " .. repeatGeneration .. " " .. soundFile)
        end
    elseif state == 0 and keycode == repeatingKeycode then
        stopTerminalKeyRepeat()
    end
    if fullscreenPending and keycode == fullscreenKeycode and state == 0 then
        fullscreenPending = false
        ToggleFullscreen()
    end
    if keycode == 64 and state == 0 then
        local released = io.open(os.getenv("XDG_RUNTIME_DIR") .. "/alttab-released", "w")
        if released then
            released:close()
        end
    end
end)

hl.bind(mainMod .. " + left",  hl.dsp.focus({ direction = "left" }))
hl.bind(mainMod .. " + right", hl.dsp.focus({ direction = "right" }))
hl.bind(mainMod .. " + up",    hl.dsp.focus({ direction = "up" }))
hl.bind(mainMod .. " + down",  hl.dsp.focus({ direction = "down" }))

for i = 1, 10 do
    local key = i % 10
    hl.bind(mainMod .. " + " .. key,             hl.dsp.focus({ workspace = i}))
    hl.bind(mainMod .. " + SHIFT + " .. key,     hl.dsp.window.move({ workspace = i }))
end

hl.bind(mainMod .. " + S",         hl.dsp.workspace.toggle_special("magic"))
hl.bind(mainMod .. " + SHIFT + S", hl.dsp.exec_cmd(os.getenv("HOME") .. "/.config/hypr/snipping-tool/snipping_tool.py snip"))

hl.bind(mainMod .. " + mouse_down", hl.dsp.focus({ workspace = "e+1" }))
hl.bind(mainMod .. " + mouse_up",   hl.dsp.focus({ workspace = "e-1" }))

hl.bind(mainMod .. " + mouse:272", hl.dsp.window.drag(),   { mouse = true })
hl.bind(mainMod .. " + mouse:273", hl.dsp.window.resize(), { mouse = true })

hl.bind("XF86AudioRaiseVolume", hl.dsp.exec_cmd("wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 5%+"), { locked = true, repeating = true })
hl.bind("XF86AudioLowerVolume", hl.dsp.exec_cmd("wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-"),      { locked = true, repeating = true })
hl.bind("XF86AudioMute",        hl.dsp.exec_cmd("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle"),     { locked = true, repeating = true })
hl.bind("XF86AudioMicMute",     hl.dsp.exec_cmd("wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle"),   { locked = true, repeating = true })
hl.bind("XF86MonBrightnessUp",  hl.dsp.exec_cmd("brightnessctl -e4 -n2 set 5%+"),                  { locked = true, repeating = true })
hl.bind("XF86MonBrightnessDown",hl.dsp.exec_cmd("brightnessctl -e4 -n2 set 5%-"),                  { locked = true, repeating = true })

hl.bind("XF86AudioNext",  hl.dsp.exec_cmd("playerctl next"),       { locked = true })
hl.bind("XF86AudioPause", hl.dsp.exec_cmd("playerctl play-pause"), { locked = true })
hl.bind("XF86AudioPlay",  hl.dsp.exec_cmd("playerctl play-pause"), { locked = true })
hl.bind("XF86AudioPrev",  hl.dsp.exec_cmd("playerctl previous"),   { locked = true })

local suppressMaximizeRule = hl.window_rule({
    name  = "suppress-maximize-events",
    match = { class = ".*" },

    suppress_event = "maximize",
})
suppressMaximizeRule:set_enabled(false)

hl.window_rule({
    name  = "fix-xwayland-drags",
    match = {
        class      = "^$",
        title      = "^$",
        xwayland   = true,
        float      = true,
        fullscreen = false,
        pin        = false,
    },

    no_focus = true,
})

hl.window_rule({
    name  = "flamewm-nested-fullscreen",
    match = { title = "^winit window$" },

    fullscreen = true,
})

hl.window_rule({
    name  = "move-hyprland-run",
    match = { class = "hyprland-run" },

    move  = "20 monitor_h-120",
    float = true,
})

hl.window_rule({
    name  = "transparent-apps",
    match = { class = "negative:^(kitty|org\\.kde\\.konsole|Minecraft.*|com\\.mojang\\.minecraft|mpv|snipping-tool|steam|steam_app_.*|steamwebhelper|crunchyroll|org\\.vinegarhq\\.Sober)$" },

    opacity = string.format("%s %s %s", themeColors.opacity, themeColors.opacity, themeColors.opacity),
})

hl.layer_rule({
    name  = "blur-wofi",
    match = { namespace = "^wofi$" },

    blur         = true,
    ignore_alpha = 0.2,
})

hl.window_rule({
    name  = "pavucontrol-popup",
    match = { class = "^org\\.pulseaudio\\.pavucontrol$" },

    float = true,
    size  = "700 500",
    move  = "monitor_w-720 40",
})

hl.layer_rule({
    name  = "blur-waybar-rofi",
    match = { namespace = "^(waybar|rofi|kewl-theme-picker|kewl-power)$" },

    blur         = true,
    ignore_alpha = 0.2,
})

local clickSound        = "pw-play " .. os.getenv("HOME") .. "/.config/hypr/sounds/app-open.mp3"
local clickReverseSound = "pw-play " .. os.getenv("HOME") .. "/.config/hypr/sounds/app-close.mp3"
local function isSnipOverlay(window)
    return window and window.title == "Snipping overlay"
end
local function quietSnipEditor(window)
    if not window or window.class ~= "snipping-tool" then
        return false
    end
    local marker = os.getenv("XDG_RUNTIME_DIR") .. "/snipping-tool-quiet-open"
    if os.remove(marker) then
        return true
    end
    return false
end
hl.on("window.open", function(window)
    if window and window.class == "kitty" then
        hl.exec_cmd("pw-play " .. os.getenv("HOME") .. "/.config/hypr/sounds/terminal-open.mp3")
        return
    end
    if not isSnipOverlay(window) and not quietSnipEditor(window) then
        hl.exec_cmd(clickSound)
    end
end)
hl.on("window.close", function(window)
    if not isSnipOverlay(window) then
        hl.exec_cmd(clickReverseSound)
    end
end)
hl.on("window.fullscreen", function(window)
    if window and window.fullscreen > 0 and window.class ~= "kitty" and not isSnipOverlay(window) and not showDesktopMuted then
        hl.exec_cmd(clickSound)
    end
end)

hl.window_rule({
    name  = "snip-editor",
    match = { class = "^snipping-tool$", title = "^Snip & Sketch$" },

    float = true,
})

hl.window_rule({
    name  = "snip-overlay",
    match = { class = "^snipping-tool$", title = "^Snipping overlay$" },

    no_anim = true,
})

dofile(os.getenv("HOME") .. "/.config/hypr/omarchy_fx.lua")

local windowGrabPlugin = os.getenv("HOME") .. "/.local/share/hyprland/plugins/kewl-window-grab.so"
local windowGrabFile = io.open(windowGrabPlugin, "r")
if windowGrabFile then
    windowGrabFile:close()
    hl.permission({ binary = windowGrabPlugin, type = "plugin", mode = "allow" })
    hl.plugin.load(windowGrabPlugin)
end

hl.window_rule({
    name  = "sober-opaque",
    match = { class = "^org\\.vinegarhq\\.Sober$" },

    opaque  = true,
    no_blur = true,
})
-- >>> rice-settings >>>
-- rice-settings-state {"blur_enabled": true, "blur_passes": 3, "animations": false}
function RiceSettingsScreenOff() hl.dispatch(hl.dsp.dpms({ action = "off" })) end
function RiceSettingsScreenOn() hl.dispatch(hl.dsp.dpms({ action = "on" })) end
hl.layer_rule({ name = "rice-settings-glass", match = { namespace = "^kewl-rice-settings$" }, blur = true, ignore_alpha = 0.2, animation = "popin 94%" })
hl.config({
    decoration = { blur = { enabled = true, passes = 3 } },
    animations = { enabled = false },
})
-- <<< rice-settings <<<

hl.window_rule({
    name  = "hide-claude-from-capture",
    match = { class = "^(com\\.anthropic\\.Claude|claude-account[0-9]+)$" },

    no_screen_share = true,
})
