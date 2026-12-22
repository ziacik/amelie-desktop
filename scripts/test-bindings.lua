local config, rule
local bindings, environment = {}, {}
local function noop() end
hl = {
	env = function(key, value) environment[key] = value end,
	monitor = noop, on = noop,
	config = function(value) config = value end,
	window_rule = function(value) rule = value end,
	dsp = {
		exec_cmd = function(command) return command end,
		focus = noop,
		window = setmetatable({}, { __index = function() return noop end }),
	},
	bind = function(key, command, options)
		assert(not bindings[key], key)
		bindings[key] = { command = command, options = options or {} }
	end,
}
dofile(arg[1])
assert(environment.GNOME_DESKTOP_SESSION_ID == "this-is-deprecated")
assert(environment.XDG_CURRENT_DESKTOP == nil, "preserve desktop names set by GDM")
assert(rule.float and rule.match.class == ".*")
assert(config.general.border_size == 0 and config.general.resize_on_border)
assert(config.general.snap.enabled and config.general.snap.monitor_gap > 0)
assert(config.decoration.shadow.enabled)
for _, key in ipairs({ "Super_L", "Super_R" }) do
	assert(bindings[key].options.release and bindings[key].command:match("amelie%-desktop launcher$"))
end
assert(bindings["SUPER + L"].command:match("amelie%-desktop lock$"))
assert(bindings["SUPER + space"].command:match("switchxkblayout all next$"))
assert(bindings["SUPER + space"].options.locked)
assert(not bindings["SUPER + SHIFT + M"])
assert(bindings["SUPER + Tab"].command:match("amelie%-desktop windows$"))
hl.dsp.window.cycle_next = function(opts) return opts.next and "next" or "prev" end
hl.dsp.window.alter_zorder = function(opts) return opts.mode end
for key, direction in pairs({ ["ALT + Tab"] = "next", ["ALT + SHIFT + Tab"] = "prev" }) do
	local calls = {}
	hl.dispatch = function(value) table.insert(calls, value) end
	bindings[key].command()
	assert(table.concat(calls, ",") == direction .. ",top")
end
assert(config.input.touchpad.natural_scroll and not config.input.natural_scroll)
for _, key in ipairs({ "AudioRaiseVolume", "AudioLowerVolume", "MonBrightnessUp",
	"MonBrightnessDown", "KbdBrightnessUp", "KbdBrightnessDown" }) do
	local binding = bindings["XF86" .. key]
	assert(binding.options.repeating and binding.options.locked, key)
end
for _, key in ipairs({ "AudioMute", "AudioMicMute", "AudioPlay", "KbdLightOnOff", "RFKill", "WLAN" }) do
	assert(not bindings["XF86" .. key].options.repeating, key)
end
for _, key in ipairs({ "Print", "SHIFT + Print" }) do
	assert(not bindings[key].options.locked)
end
assert(bindings.Print.command:match("controls%.sh Print$"))
assert(bindings["SHIFT + Print"].command:match("controls%.sh Region$"))
for key, binding in pairs(bindings) do
	if key:match("^XF86") then
		assert(binding.command:match("controls%.sh " .. key:sub(5) .. "$"), key)
	end
end
