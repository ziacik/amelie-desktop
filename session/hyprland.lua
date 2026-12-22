local root = "/usr/local/lib/amelie-desktop/"
local shell = root .. "amelie-desktop"

hl.env("AMELIE_SESSION", "1")
-- Electron's synchronous keyring selector checks this legacy hint after XDG.
-- Keep it local to Hyprland's children so other login sessions are unaffected.
hl.env("GNOME_DESKTOP_SESSION_ID", "this-is-deprecated")
hl.monitor({ output = "", mode = "preferred", position = "auto", scale = "auto" })
hl.config({
	input = {
		kb_layout = "us,sk", touchpad = { natural_scroll = true },
		-- Let the pointer move independently of keyboard focus, even over tiled windows.
		follow_mouse = 2, float_switch_override_focus = 0,
	},
	general = {
		gaps_in = 0, gaps_out = 0, border_size = 0,
		resize_on_border = true, extend_border_grab_area = 6,
		snap = { enabled = true, monitor_gap = 14, window_gap = 0 },
	},
	decoration = {
		rounding = 10,
		shadow = { enabled = true, range = 22, render_power = 3, color = 0x520b080d },
	},
})

-- Let applications choose their own size. Super+V still opts a window into tiling.
hl.window_rule({ match = { class = ".*" }, float = true })

hl.on("hyprland.start", function()
	hl.exec_cmd("/usr/bin/python3 -I " .. root .. "monitors.py")
	hl.exec_cmd(root .. "wallpaper")
	hl.exec_cmd(shell .. " panel")
end)

-- A bare modifier on release lets Hyprland suppress Focus after a chord.
for _, key in ipairs({ "Super_L", "Super_R" }) do
	hl.bind(key, hl.dsp.exec_cmd(shell .. " launcher"), { release = true })
end
hl.bind("SUPER + space", hl.dsp.exec_cmd("/usr/bin/hyprctl switchxkblayout all next"), { locked = true })
hl.bind("SUPER + Return", hl.dsp.exec_cmd("/usr/bin/foot"))
hl.bind("SUPER + L", hl.dsp.exec_cmd(shell .. " lock"))

-- Hyprland renders floating windows allowed above a maximized/fullscreen
-- client in a separate pass. Raising that client alone cannot cover them.
local function restack(active)
	local workspace = active.workspace
	if (active.fullscreen or 0) > 0 and workspace then
		local windows = workspace:get_windows()
		-- Lower in reverse stacking order to preserve the order of the floats.
		for i = #windows, 1, -1 do
			local other = windows[i]
			if other.address ~= active.address and other.mapped and other.floating
				and not other.hidden and not other.pinned then
				hl.dispatch(hl.dsp.window.alter_zorder({ mode = "bottom", window = other }))
			end
		end
	elseif active.floating then
		hl.dispatch(hl.dsp.window.alter_zorder({ mode = "top", window = active }))
	end
end

-- Wait until focus settles, including selection from the window picker.
hl.on("window.active", function(window)
	if not window then return end
	local address = window.address
	hl.timer(function()
		local active = hl.get_active_window()
		if active and active.address == address then restack(active) end
	end, { type = "oneshot", timeout = 1 })
end)

hl.bind("ALT + Tab", hl.dsp.window.cycle_next({ next = true }))
hl.bind("ALT + SHIFT + Tab", hl.dsp.window.cycle_next({ next = false }))
hl.bind("SUPER + Tab", hl.dsp.exec_cmd(shell .. " windows"))
hl.bind("ALT + F4", hl.dsp.window.close())
hl.bind("SUPER + V", hl.dsp.window.float({ action = "toggle" }))
hl.bind("SUPER + mouse:272", hl.dsp.window.drag(), { mouse = true })
hl.bind("SUPER + mouse:273", hl.dsp.window.resize(), { mouse = true })

for _, direction in ipairs({ "left", "right", "up", "down" }) do
	hl.bind("SUPER + " .. direction, hl.dsp.focus({ direction = direction }))
end
for i = 1, 9 do
	hl.bind("SUPER + " .. i, hl.dsp.focus({ workspace = i }))
	hl.bind("SUPER + SHIFT + " .. i, hl.dsp.window.move({ workspace = i }))
end

local controls = "/usr/bin/bash " .. root .. "controls.sh "
for _, key in ipairs({
	"AudioRaiseVolume", "AudioLowerVolume", "MonBrightnessUp",
	"MonBrightnessDown", "KbdBrightnessUp", "KbdBrightnessDown",
}) do
	hl.bind("XF86" .. key, hl.dsp.exec_cmd(controls .. key), { locked = true, repeating = true })
end
for _, key in ipairs({
	"AudioMute", "AudioMicMute", "KbdLightOnOff", "AudioPlay",
	"AudioPause", "AudioNext", "AudioPrev", "AudioStop",
}) do
	hl.bind("XF86" .. key, hl.dsp.exec_cmd(controls .. key), { locked = true })
end
hl.bind("XF86RFKill", hl.dsp.exec_cmd(controls .. "RFKill"))
hl.bind("XF86WLAN", hl.dsp.exec_cmd(controls .. "WLAN"))
hl.bind("Print", hl.dsp.exec_cmd(controls .. "Print"))
hl.bind("SHIFT + Print", hl.dsp.exec_cmd(controls .. "Region"))
