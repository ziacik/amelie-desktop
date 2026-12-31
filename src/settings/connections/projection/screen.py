"""Portal session and GStreamer pipelines, embedded after the WFD transport."""
import json
import os
import sys

import gi
gi.require_version("Gst", "1.0")
gi.require_version("GstVideo", "1.0")
from gi.repository import Gio, GLib, Gst, GstVideo

PORTAL = "org.freedesktop.portal.Desktop"
DESKTOP = "/org/freedesktop/portal/desktop"
CAST = "org.freedesktop.portal.ScreenCast"
REQUEST = "org.freedesktop.portal.Request"
SESSION = "org.freedesktop.portal.Session"
REQUIRED = ("pipewiresrc", "appsink", "appsrc", "videorate", "videoscale", "videoconvert",
	"x264enc", "h264parse", "mpegtsmux", "rtpmp2tpay", "udpsink")


class Declined(Exception):
	pass


def report(status):
	print(status, flush=True)


def drain():
	context = GLib.MainContext.default()
	for _ in range(32):
		if not context.iteration(False):
			break


class Portal:
	def __init__(self):
		self.bus = Gio.bus_get_sync(Gio.BusType.SESSION)
		self.bus.set_exit_on_close(False)
		self.owner = None
		self.session = None
		self.pending = None
		self.response = None
		self.closed = False
		# Activate the broker through its public interface. Pin the owner before
		# asking for any permission and fail if it disappears.
		reply = self.bus.call_sync(PORTAL, DESKTOP, "org.freedesktop.DBus.Properties",
			"Get", GLib.Variant("(ss)", (CAST, "AvailableSourceTypes")), None, 0, 4000)
		check(reply.unpack()[0] & 1)
		self.owner = self.bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus",
			"org.freedesktop.DBus", "GetNameOwner", GLib.Variant("(s)", (PORTAL,)),
			None, 0, 2500).unpack()[0]
		self.bus.signal_subscribe(self.owner, REQUEST, "Response", None, None, 0, self.on_response)
		self.bus.signal_subscribe(self.owner, SESSION, "Closed", None, None, 0, self.on_close)
		self.bus.signal_subscribe("org.freedesktop.DBus", "org.freedesktop.DBus", "NameOwnerChanged",
			"/org/freedesktop/DBus", PORTAL, 0, self.on_owner)

	def on_response(self, _bus, _name, path, _iface, _member, args):
		if self.pending == path:
			self.response = args.unpack()

	def on_close(self, _bus, _name, path, *_args):
		if self.session == path:
			self.closed = True

	def on_owner(self, _bus, _name, _path, _iface, _member, args):
		if args.unpack()[2] != self.owner:
			self.closed = True

	def alive(self):
		drain()
		return not self.closed and not self.bus.is_closed()

	async def request(self, method, data):
		self.response = None
		self.pending, = self.bus.call_sync(self.owner, DESKTOP, CAST, method,
			data, None, 0, 5000).unpack()
		while self.response is None:
			if not self.alive():
				raise Declined()
			await asyncio.sleep(.015)
		self.pending = None
		code, result = self.response
		if code:
			raise Declined()
		return result

	async def select(self):
		response = await self.request("CreateSession", GLib.Variant("(a{sv})", ({
			"session_handle_token": GLib.Variant("s", "amelie_" + secrets.token_hex(12)),
		},)))
		self.session = response["session_handle"]
		await self.request("SelectSources", GLib.Variant("(oa{sv})", (self.session, {
			"types": GLib.Variant("u", 1), "multiple": GLib.Variant("b", False),
			"cursor_mode": GLib.Variant("u", 1),
		})))
		result = await self.request("Start", GLib.Variant("(osa{sv})", (self.session, "", {})))
		streams = result["streams"]
		check(len(streams) == 1 and streams[0][1].get("source_type") == 1 and self.alive())
		reply, handles = self.bus.call_with_unix_fd_list_sync(self.owner, DESKTOP, CAST,
			"OpenPipeWireRemote", GLib.Variant("(oa{sv})", (self.session, {})), None, 0, 4000, None)
		return handles.get(reply.unpack()[0]), streams[0][0]

	def close(self):
		for path, iface in ((self.pending, REQUEST), (self.session, SESSION)):
			if path and not self.closed:
				try:
					self.bus.call_sync(self.owner, path, iface, "Close", None, None, 0, 500)
				except GLib.Error:
					pass


class Screen:
	def __init__(self):
		self.capture = None
		self.encoder = None
		self.sample = None
		self.paused = False
		self.started = False
		self.last = time.monotonic()

	def open(self, descriptor, node):
		self.capture = Gst.parse_launch("pipewiresrc name=portal do-timestamp=true ! video/x-raw,format=RGBA ! "
			"appsink name=frames sync=false drop=true max-buffers=1 enable-last-sample=false")
		src = self.capture.get_by_name("portal")
		src.set_property("fd", descriptor)
		src.set_property("path", str(node))
		self.frames = self.capture.get_by_name("frames")
		check(self.capture.set_state(Gst.State.PLAYING) != Gst.StateChangeReturn.FAILURE)
		self.last = time.monotonic()

	def play(self, fmt, link, peer, port):
		width, height, rate, profile = fmt
		check(self.sample is not None)
		# Encoder and caps choices are fixed here. Received text never enters
		# a GStreamer expression. Keep the desktop's aspect ratio.
		config = "constrained-baseline" if profile == 1 else "high"
		encoder = ("x264enc tune=zerolatency speed-preset=veryfast bitrate=3500 "
			"bframes=0 key-int-max=30 byte-stream=true vbv-buf-capacity=150 ")
		if profile == 2:
			encoder += "dct8x8=true "
		self.encoder = Gst.parse_launch(
			"appsrc name=raw is-live=true do-timestamp=true format=time max-buffers=2 leaky-type=downstream ! "
			"videorate skip-to-first=true max-duplication-time=300000000 ! videoconvert ! videoscale add-borders=true ! "
			f"video/x-raw,format=I420,width={width},height={height},pixel-aspect-ratio=1/1,framerate={rate}/1 ! "
			+ encoder + f"! video/x-h264,profile={config},level=(string)3.1,stream-format=byte-stream ! "
			"h264parse config-interval=-1 ! queue max-size-buffers=2 ! mux.sink_4113 "
			"mpegtsmux name=mux alignment=7 ! rtpmp2tpay pt=33 mtu=1400 ! "
			"udpsink name=out sync=false async=false")
		self.raw = self.encoder.get_by_name("raw")
		self.raw.set_property("caps", self.sample.get_caps())
		self.out = self.encoder.get_by_name("out")
		self.out.set_property("host", peer)
		self.out.set_property("port", port)
		self.out.set_property("socket", Gio.Socket.new_from_fd(os.dup(link.fileno())))
		check(self.encoder.set_state(Gst.State.PLAYING) != Gst.StateChangeReturn.FAILURE)

	def keyframe(self):
		event = GstVideo.video_event_new_upstream_force_key_unit(Gst.CLOCK_TIME_NONE, True, 0)
		self.out.get_static_pad("sink").push_event(event)

	def step(self):
		for pipeline in (self.capture, self.encoder):
			if pipeline and pipeline.get_bus().pop_filtered(Gst.MessageType.ERROR | Gst.MessageType.EOS):
				raise Incompatible()
		if self.encoder is not None and not self.started and self.out.get_property("bytes-served") > 0:
			self.started = True
			report("streaming")
		frame = self.frames.emit("try-pull-sample", 0)
		if frame is None:
			if time.monotonic() - self.last > 4:
				raise TimeoutError()
			return
		self.last = time.monotonic()
		if self.sample is None:
			report("selected")
		self.sample = frame
		if self.encoder is None or self.paused:
			return
		# Share only current frame memory. Timestamps start at the independent
		# encoder's clock so negotiation time cannot create an initial backlog.
		value = frame.get_buffer()
		buffer = value.copy_region(Gst.BufferCopyFlags.MEMORY | Gst.BufferCopyFlags.META, 0, value.get_size())
		check(self.raw.emit("push-buffer", buffer) == Gst.FlowReturn.OK)

	def stop(self):
		for pipeline in (self.encoder, self.capture):
			if pipeline:
				pipeline.set_state(Gst.State.NULL)
		self.sample = None


async def run_projection(screen, reader):
	data = await asyncio.wait_for(reader.readline(), 65)
	if not data:
		return
	config = json.loads(data)
	link = Transport(**config)
	await project(link, screen)


async def run():
	Gst.init(None)
	if not all(Gst.ElementFactory.find(el) for el in REQUIRED):
		report("codec")
		return
	if sys.argv[1:] == ["probe"]:
		report("ready")
		return
	reader = asyncio.StreamReader(limit=4096)
	await asyncio.get_running_loop().connect_read_pipe(lambda: asyncio.StreamReaderProtocol(reader), sys.stdin)
	portal = Portal()
	screen = Screen()
	transfer = None
	try:
		fd, node = await asyncio.wait_for(portal.select(), 85)
		screen.open(fd, node)
		transfer = asyncio.create_task(run_projection(screen, reader))
		while portal.alive() and not reader.at_eof():
			if transfer.done():
				await transfer
				break
			screen.step()
			await asyncio.sleep(.012)
		report("stopped")
	finally:
		screen.stop()
		if transfer is not None and not transfer.done():
			transfer.cancel()
		portal.close()


if __name__ == "__main__":
	try:
		asyncio.run(run())
	except Declined:
		report("cancelled")
	except (asyncio.TimeoutError, TimeoutError):
		report("timeout")
	except (asyncio.IncompleteReadError, OSError):
		report("lost")
	except GLib.Error:
		report("service")
	except Exception:
		report("failed")
