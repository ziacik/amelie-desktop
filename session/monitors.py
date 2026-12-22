"""Restore a matching GNOME display profile at Amélie login."""

import json
import os
from pathlib import Path
import re
import subprocess
import sys
import xml.etree.ElementTree as ET


def supported_mode(mode, output):
	width = int(mode.findtext("width"))
	height = int(mode.findtext("height"))
	rate = float(mode.findtext("rate"))
	best = None
	for candidate in output["availableModes"]:
		match = re.fullmatch(rf"{width}x{height}@([0-9]+(?:\.[0-9]+)?)Hz", candidate)
		if match:
			delta = abs(float(match[1]) - rate)
			# Hyprland reports hundredths of Hz. Keep 59.94 distinct from 60.
			if delta <= 0.01 and (best is None or delta < best[0]):
				best = (delta, candidate[:-2])
	return best[1] if best else None


def profile(config, outputs):
	if config.findtext("layoutmode", "logical") != "logical":
		return None
	remaining = outputs.copy()
	rules = []
	for logical in config.findall("logicalmonitor"):
		monitor, = logical.findall("monitor")
		spec = monitor.find("monitorspec")
		name = spec.findtext("connector")
		output = remaining.pop(name)
		serial = spec.findtext("serial", "")
		if serial not in ("", "unknown", "0", "0x00000000") and output.get("serial"):
			if serial != output["serial"]:
				return None
		mode = monitor.find("mode")
		if mode.find("flag") is not None or not re.fullmatch(r"[a-zA-Z0-9_-]+", name):
			return None
		selected = supported_mode(mode, output)
		x, y = int(logical.findtext("x")), int(logical.findtext("y"))
		scale = float(logical.findtext("scale", "1"))
		if not selected or not 0.25 <= scale <= 8 or not (0 <= x <= 100000 and 0 <= y <= 100000):
			return None
		if logical.findtext("transform/rotation", "normal") != "normal" or logical.findtext("transform/flipped", "no") != "no":
			return None
		rules.append(f'hl.monitor({{ output = "{name}", mode = "{selected}", position = "{x}x{y}", scale = {scale:g} }})')
	if rules and not remaining:
		return "\n".join(rules)


def select_rules(root, monitors):
	if root.tag != "monitors" or root.get("version") != "2":
		return None
	outputs = {monitor["name"]: monitor for monitor in monitors}
	matches = set()
	for config in root.findall("configuration"):
		try:
			rules = profile(config, outputs)
		except (AttributeError, KeyError, TypeError, ValueError):
			continue
		if rules:
			matches.add(rules)
	if len(matches) == 1:
		return matches.pop()


def hyprctl(*args):
	return subprocess.check_output(["/usr/bin/hyprctl", *args], text=True, timeout=3).strip()


def main():
	path = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "monitors.xml"
	if not path.is_file():
		return
	root = ET.parse(path).getroot()
	rules = select_rules(root, json.loads(hyprctl("-j", "monitors", "all")))
	if not rules:
		print("Amélie: no unique compatible GNOME display profile", file=sys.stderr)
	elif "--dry-run" in sys.argv:
		print(rules)
	else:
		result = hyprctl("eval", rules)
		if result != "ok":
			print(f"Amélie: {result}", file=sys.stderr)


if __name__ == "__main__":
	try:
		main()
	except (OSError, ET.ParseError, subprocess.SubprocessError, KeyError, ValueError, TypeError) as error:
		print(f"Amélie: cannot restore GNOME monitors: {error}", file=sys.stderr)
