local config, rule
local bindings = {}
local function noop() end
hl = {
	env = noop, monitor = noop, on = noop,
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
