import importlib.util
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET

spec = importlib.util.spec_from_file_location("monitors", sys.argv.pop(1))
monitors = importlib.util.module_from_spec(spec)
spec.loader.exec_module(monitors)


def config(count):
	xml = ET.Element("configuration")
	for index in range(count):
		xml.append(ET.fromstring(f"""
			<logicalmonitor>
				<x>{index * 1920}</x><y>0</y><scale>1</scale>
				<monitor>
					<monitorspec><connector>DP-{index+1}</connector><serial>ABC{index}</serial></monitorspec>
					<mode><width>1920</width><height>1080</height><rate>{59.94006 if index == 2 else 60}</rate></mode>
				</monitor>
			</logicalmonitor>"""))
	return xml


class Profiles(unittest.TestCase):
	def setUp(self):
		self.root = ET.Element("monitors", version="2")
		self.root.append(config(3))
		self.outputs = [
			dict(name=f"DP-{i+1}", serial=f"ABC{i}", availableModes=[
				"1920x1080@144.00Hz", "1920x1080@60.00Hz", "1920x1080@59.94Hz"
			]) for i in range(3)
		]

	def rules(self):
		return monitors.select_rules(self.root, self.outputs)

	def test_login(self):
		with tempfile.TemporaryDirectory() as tmp, patch.dict(os.environ, XDG_CONFIG_HOME=tmp):
			path = Path(tmp) / "monitors.xml"
			ET.ElementTree(self.root).write(path)
			before = path.read_bytes()
			with patch.object(monitors, "hyprctl", side_effect=[json.dumps(self.outputs), "ok"]) as ctl:
				monitors.main()
				ctl.assert_called_with("eval", self.rules())
			self.assertEqual(path.read_bytes(), before)
		self.assertIn('output = "DP-3", mode = "1920x1080@59.94", position = "3840x0"', self.rules())

	def test_two_displays(self):
		self.outputs.pop()
		self.assertIsNone(self.rules())
		self.root.append(config(2))
		self.assertEqual(self.rules().count("hl.monitor"), 2)

	def test_unsupported_rate(self):
		self.outputs[2]["availableModes"].pop()
		self.assertIsNone(self.rules())

	def test_different_display(self):
		self.outputs[0]["serial"] = "other"
		self.assertIsNone(self.rules())

	def test_ambiguous(self):
		other = config(3)
		other.find(".//rate").text = "144"
		self.root.append(other)
		self.assertIsNone(self.rules())

	def test_incomplete(self):
		self.root.find(".//rate").text = "bad"
		self.assertIsNone(self.rules())

	def test_mirror(self):
		ET.SubElement(self.root.find(".//logicalmonitor"), "monitor")
		self.assertIsNone(self.rules())


if __name__ == "__main__":
	unittest.main()
