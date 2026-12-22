local root = "/usr/local/lib/amelie-desktop/"
local shell = root .. "amelie-desktop"

hl.env("AMELIE_SESSION", "1")
hl.monitor({ output = "", mode = "preferred", position = "auto", scale = "auto" })
hl.config({
	input = { kb_layout = "us,sk" },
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
local function cycle(forward)
	return function()
		hl.dispatch(hl.dsp.window.cycle_next({ next = forward }))
		hl.dispatch(hl.dsp.window.alter_zorder({ mode = "top" }))
	end
end
hl.bind("ALT + Tab", cycle(true))
hl.bind("ALT + SHIFT + Tab", cycle(false))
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
