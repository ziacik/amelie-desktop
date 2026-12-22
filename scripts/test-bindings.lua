local config, rule, active
local events, timers = {}, {}
local bindings, environment = {}, {}
local function noop() end
hl = {
	env = function(key, value) environment[key] = value end,
	monitor = noop,
	on = function(event, handler) events[event] = handler end,
	get_active_window = function() return active end,
	timer = function(callback, opts)
		assert(opts.type == "oneshot" and opts.timeout > 0)
		table.insert(timers, callback)
	end,
	config = function(value) config = value end,
	window_rule = function(value) rule = value end,
	dsp = {
		exec_cmd = function(command) return command end,
		focus = noop,
		window = setmetatable({
			cycle_next = function(opts) return opts.next and "next" or "prev" end,
			alter_zorder = function(opts) return opts end,
		}, { __index = function() return noop end }),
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
assert(bindings["ALT + Tab"].command == "next")
assert(bindings["ALT + SHIFT + Tab"].command == "prev")
assert(config.input.follow_mouse == 2 and config.input.float_switch_override_focus == 0)

-- Model overlapping windows and two switches before the next event loop turn.
local a, b = { address = "0xa", floating = true }, { address = "0xb", floating = true }
local top, raises = a, 0
hl.dispatch = function(opts)
	assert(opts.mode == "top" and opts.window == active)
	top, raises = opts.window, raises + 1
end
local function focus(window)
	active = window
	events["window.active"](window)
end
local function flush()
	for _, callback in ipairs(timers) do callback() end
	timers = {}
end
focus(b)
assert(top == a)
flush()
assert(top == b and raises == 1)
focus(a)
focus(b)
flush()
assert(top == b and raises == 2)
focus(a)
focus(nil)
flush()
focus({ address = "0xc", floating = false })
flush()
assert(raises == 2)

-- Maximized clients occupy their own layer. Raising the browser alone
-- cannot clear another client's permission to render above that layer.
local browser = { address = "0xd", fullscreen = 1, floating = false }
local terminal = { address = "0xe", floating = true, mapped = true }
local editor = { address = "0xf", floating = true, mapped = true }
local pinned = { address = "0x10", floating = true, mapped = true, pinned = true }
local hidden = { address = "0x11", floating = true, mapped = true, hidden = true }
local workspace = {
	get_windows = function() return { browser, terminal, editor, pinned, hidden } end,
}
browser.workspace, terminal.workspace, editor.workspace = workspace, workspace, workspace
local above = { [terminal] = true, [editor] = true }
hl.dispatch = function(opts)
	local target = opts.window
	assert(target == terminal or target == editor)
	if opts.mode == "bottom" then
		assert(active == browser)
		above[target] = false
	else
		assert(opts.mode == "top" and target == active)
		above[target] = true
	end
end
for _, mode in ipairs({ 1, 2 }) do
	browser.fullscreen = mode
	focus(browser)
	flush()
	assert(not above[terminal] and not above[editor], "floating window obscures browser")
	focus(terminal)
	flush()
	assert(above[terminal], "cannot switch back to terminal")
	focus(browser)
	focus(editor)
	flush()
	assert(above[editor] and above[terminal], "stale switch hid a window")
	browser.floating = true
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
