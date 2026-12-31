"""A private Wi-Fi Display receiver. All TCP and UDP traffic stays on loopback."""
import asyncio
import os
from pathlib import Path
import socket
import sys
import time

import gi
gi.require_version("Gst", "1.0")
from gi.repository import Gst

Gst.init(None)
here = Path(__file__).resolve().parent
folder = here.parent / "src/settings/connections/projection"
source = {"__name__": "projection_test"}
for part in ("wfd.py", "screen.py"):
	exec(compile((folder / part).read_text(), part, "exec"), source)
SOURCE = "127.0.0.1"
RECEIVER = "127.0.0.2"


class Sink:
	def __init__(self):
		self.pipeline = Gst.parse_launch(
			'udpsrc name=video address=127.0.0.2 port=0 caps="application/x-rtp,media=video,clock-rate=90000,'
			'encoding-name=MP2T,payload=33" ! rtpmp2tdepay ! tsdemux ! h264parse ! avdec_h264 ! '
			'videoconvert ! videoscale ! video/x-raw,format=RGB,width=160,height=96 ! '
			'appsink name=pixels sync=false drop=true max-buffers=1')
		self.pixels = self.pipeline.get_by_name("pixels")
		assert self.pipeline.set_state(Gst.State.PLAYING) != Gst.StateChangeReturn.FAILURE
		self.port = self.pipeline.get_by_name("video").get_property("port")
		self.writer = None
		self.sequence = 20

	async def request(self, method, headers=()):
		self.sequence += 1
		path = "*" if method == "OPTIONS" else self.uri
		options = "".join(f"{line}\r\n" for line in headers)
		self.writer.write(f"{method} {path} RTSP/1.0\r\nCSeq: {self.sequence}\r\n{options}\r\n".encode())
		await self.writer.drain()
		start, values, _ = await self.read()
		assert start.startswith("RTSP/1.0 200") and int(values["cseq"]) == self.sequence
		return values

	async def read(self):
		message = (await self.reader.readuntil(b"\r\n\r\n")).decode("ascii").split("\r\n")
		headers = {key.lower(): value.strip() for key, value in (v.split(":", 1) for v in message[1:] if v)}
		data = await self.reader.readexactly(int(headers.get("content-length", 0)))
		return message[0], headers, data.decode("ascii")

	async def answer(self, method, body=""):
		start, headers, data = await self.read()
		assert start.startswith(method + " "), start
		reply = (f'RTSP/1.0 200 OK\r\nCSeq: {headers["cseq"]}\r\n'
			f'Content-Length: {len(body)}\r\n\r\n{body}')
		self.writer.write(reply.encode())
		await self.writer.drain()
		return data

	async def connect(self, profile="01", mask="00000021"):
		for _ in range(500):
			try:
				self.reader, self.writer = await asyncio.open_connection(SOURCE, 7236, local_addr=(RECEIVER, 0))
				break
			except ConnectionRefusedError:
				await asyncio.sleep(.025)
		assert self.writer is not None
		await self.answer("OPTIONS")
		public = await self.request("OPTIONS", ["Require: org.wfa.wfd1.0"])
		assert "org.wfa.wfd1.0" in public["public"]
		offer = (f"wfd_video_formats: 00 00 {profile} 01 {mask} 00000000 00000000 00 0000 0000 00 none none\r\n"
			"wfd_audio_codecs: LPCM 00000002 00\r\n"
			"wfd_content_protection: none\r\n"
			f"wfd_client_rtp_ports: RTP/AVP/UDP;unicast {self.port} 0 mode=play\r\n")
		query = await self.answer("GET_PARAMETER", offer)
		assert "wfd_video_formats" in query
		params = await self.answer("SET_PARAMETER")
		self.uri = f"rtsp://{SOURCE}:7236/wfd1.0/streamid=0"
		assert self.uri in params and "wfd_audio_codecs: none" in params
		assert "wfd_trigger_method: SETUP" in await self.answer("SET_PARAMETER")
		reply = await self.request("SETUP", [f"Transport: RTP/AVP/UDP;unicast;client_port={self.port}"])
		self.session = "Session: " + reply["session"].split(";")[0]
		assert not self.pixels.emit("try-pull-sample", 0)
		await self.request("PLAY", [self.session])

	def next(self):
		message = self.pipeline.get_bus().pop_filtered(Gst.MessageType.ERROR)
		if message:
			raise RuntimeError(message.parse_error())
		sample = self.pixels.emit("try-pull-sample", 0)
		if not sample:
			return None
		buffer = sample.get_buffer()
		rgb = buffer.extract_dup(0, buffer.get_size())
		assert len(rgb) == 160 * 96 * 3
		# Percentage of bright green pixels on the selected monitor.
		return sum(1 for r,g,b in zip(rgb[0::3], rgb[1::3], rgb[2::3])
			if g > 120 and g > r * 2 and g > b * 1.6) / (160*96)

	async def frame(self, predicate):
		for _ in range(600):
			fraction = self.next()
			if fraction is not None and predicate(fraction):
				return
			await asyncio.sleep(.01)
		raise TimeoutError("No matching decoded picture")

	def close(self):
		if self.writer:
			self.writer.close()
		self.pipeline.set_state(Gst.State.NULL)


async def codec_test(profile, mask):
	link = source["Transport"](SOURCE, 8, "lo", RECEIVER)
	assert link.accepts(RECEIVER) and not link.accepts("127.0.0.3") and not link.accepts(SOURCE)
	screen = source["Screen"]()
	screen.capture = Gst.parse_launch("videotestsrc pattern=green is-live=true ! "
		"video/x-raw,format=RGBA,width=640,height=480,framerate=15/1 ! appsink name=frames drop=true max-buffers=1 sync=false")
	screen.frames = screen.capture.get_by_name("frames")
	screen.capture.set_state(Gst.State.PLAYING)
	sink = Sink()
	async def send():
		while True:
			screen.step()
			await asyncio.sleep(.012)
	async def verify():
		await sink.connect(profile, mask)
		await sink.frame(lambda percent: percent > .58)
		for _ in range(100):
			if screen.started:
				break
			await asyncio.sleep(.01)
		assert screen.started
		await sink.request("TEARDOWN", [sink.session])
		print("Decoded H.264 over RTP", profile, mask, flush=True)
	stream = asyncio.create_task(send())
	try:
		while screen.sample is None:
			await asyncio.sleep(.02)
		await asyncio.gather(source["project"](link, screen), verify())
	finally:
		stream.cancel()
		try:
			await stream
		except asyncio.CancelledError:
			pass
		sink.close()
		screen.stop()


async def test():
	for invalid in ["", "wfd_video_formats: none", "wfd_client_rtp_ports: RTP/AVP/UDP;unicast 0 0 mode=play",
			"wfd_video_formats: 01 00 05\r\nwfd_video_formats: none"]:
		try:
			source["capabilities"](invalid)
			raise AssertionError("Invalid media response")
		except source["Incompatible"]:
			pass
	await asyncio.wait_for(codec_test("01", "00000021"), 15)
	await asyncio.wait_for(codec_test("02", "00000001"), 15)


async def receive_desktop(mode):
	root = Path(os.environ["AMELIE_PROJECTION_TEST"])
	assert str(root).startswith("/tmp/amelie-projection.")
	assert str(root) == os.environ["HOME"] == os.environ["XDG_RUNTIME_DIR"]
	assert os.environ["DBUS_SYSTEM_BUS_ADDRESS"].startswith(f"unix:path={root}/bus")
	sink = Sink()
	try:
		await sink.connect()
		await sink.frame(lambda percent: percent == 0)
		# A solid green Wayland window starts on the unshared display.
		gi.require_version("Gtk", "3.0")
		from gi.repository import Gtk
		app = Gtk.Window()
		app.set_decorated(False)
		app.set_default_size(520, 380)
		app.set_title("Zelené okno")
		style = Gtk.CssProvider()
		style.load_from_data(b"window { background: #00cc44; }")
		app.get_style_context().add_provider(style, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
		app.show_all()
		for _ in range(60):
			source["drain"]()
			fraction = sink.next()
			assert fraction is None or fraction < .001
			await asyncio.sleep(.012)
		(root / "move").touch()
		for _ in range(600):
			source["drain"]()
			fraction = sink.next()
			if fraction is not None and fraction > .09:
				break
			await asyncio.sleep(.01)
		else:
			raise TimeoutError("The chosen monitor never received the window")
		print("Selected output verified by decoded video before and after the move", flush=True)
		(root / "seen").touch()
		if mode == "loss":
			sink.writer.close()
		else:
			# Stop, output removal, lock or loss of the peer must close RTSP.
			assert not await asyncio.wait_for(sink.reader.read(1), 8)
		await asyncio.sleep(.4)
		sink.next()
		await asyncio.sleep(.32)
		assert sink.next() is None
		app.destroy()
		source["drain"]()
	finally:
		sink.close()


if __name__ == "__main__":
	if len(sys.argv) == 1:
		asyncio.run(test())
	else:
		asyncio.run(receive_desktop(sys.argv[1]))
