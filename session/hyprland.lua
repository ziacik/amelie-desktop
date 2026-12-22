local root = "/usr/local/lib/amelie-desktop/"
local shell = root .. "amelie-desktop"

hl.env("AMELIE_SESSION", "1")
-- Electron's synchronous keyring selector checks this legacy hint after XDG.
-- Keep it local to Hyprland's children so other login sessions are unaffected.
hl.env("GNOME_DESKTOP_SESSION_ID", "this-is-deprecated")
hl.monitor({ output = "", mode = "preferred", position = "auto", scale = "auto" })
hl.config({
	input = { kb_layout = "us,sk", touchpad = { natural_scroll = true } },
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

-- Only continuous controls should repeat when held.
local function laptop_key(key, command, repeatable)
	hl.bind("XF86" .. key, hl.dsp.exec_cmd("/usr/bin/" .. command), {
		locked = true, repeating = repeatable or false,
	})
end
laptop_key("AudioRaiseVolume", "wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 5%+", true)
laptop_key("AudioLowerVolume", "wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-", true)
laptop_key("AudioMute", "wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle")
laptop_key("AudioMicMute", "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle")
laptop_key("MonBrightnessUp", "brightnessctl -c backlight set +5%", true)
laptop_key("MonBrightnessDown", "brightnessctl -c backlight -n1 set 5%-", true)
local keyboard = "brightnessctl -d '*kbd_backlight*' "
laptop_key("KbdBrightnessUp", keyboard .. "set +1", true)
laptop_key("KbdBrightnessDown", keyboard .. "set 1-", true)
laptop_key("KbdLightOnOff", keyboard .. 'get | grep -qx 0 && level=100% || level=0; ' .. keyboard .. 'set "$level"')
laptop_key("AudioPlay", "playerctl play-pause")
laptop_key("AudioPause", "playerctl pause")
laptop_key("AudioNext", "playerctl next")
laptop_key("AudioPrev", "playerctl previous")
laptop_key("AudioStop", "playerctl stop")

-- In a mixed state, block all radios together. Never invert each separately.
hl.bind("XF86RFKill", hl.dsp.exec_cmd(
	"grep -qx 0 /sys/class/rfkill/rfkill*/soft; case $? in 0) rfkill block all;; 1) rfkill unblock all;; esac"))
hl.bind("XF86WLAN", hl.dsp.exec_cmd("/usr/bin/rfkill toggle wlan"))

local copy_png = " | /usr/bin/wl-copy --type image/png"
hl.bind("Print", hl.dsp.exec_cmd("/usr/bin/grim -" .. copy_png))
hl.bind("SHIFT + Print", hl.dsp.exec_cmd('area=$(/usr/bin/slurp) && /usr/bin/grim -g "$area" -' .. copy_png))
