local root = "/usr/local/lib/amelie-desktop/"
local shell = root .. "amelie-desktop"

hl.monitor({ output = "", mode = "preferred", position = "auto", scale = "auto" })
hl.config({
	input = { kb_layout = "us,sk", kb_options = "grp:alt_shift_toggle" },
	general = { gaps_in = 5, gaps_out = 10, border_size = 1 },
	decoration = { rounding = 12 },
})

hl.on("hyprland.start", function()
	hl.exec_cmd("/usr/bin/swaybg -m fill -i " .. root .. "montmartre.png")
	hl.exec_cmd(shell .. " panel")
end)

hl.bind("SUPER + space", hl.dsp.exec_cmd(shell .. " launcher"))
hl.bind("SUPER + Return", hl.dsp.exec_cmd("/usr/bin/foot"))
hl.bind("SUPER + SHIFT + M", hl.dsp.exec_cmd("/usr/bin/hyprshutdown"))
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
