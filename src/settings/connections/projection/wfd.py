"""One Wi-Fi Display source and one negotiated RTP destination on the P2P link."""
import asyncio
import ipaddress
import re
import secrets
import socket
import time
from dataclasses import dataclass

CONTROL_PORT = 7236
ROOT = "rtsp://localhost/wfd1.0"
REQUIRE = "org.wfa.wfd1.0"
# CEA 720p30, then the mandatory 640x480p60 fallback.
FORMATS = [(1 << 5, 1280, 720, 30), (1, 640, 480, 60)]


class Incompatible(Exception):
	pass


def check(condition):
	if not condition:
		raise Incompatible()


def fields(lines):
	parsed = {}
	for line in lines:
		key, sep, value = line.partition(":")
		key = key.lower()
		check(sep and re.fullmatch(r"[a-z0-9_-]+", key) and key not in parsed)
		parsed[key] = value.strip()
	return parsed


@dataclass(frozen=True)
class Packet:
	start: str
	headers: dict
	body: str

	@property
	def method(self):
		return self.start.split(" ", 1)[0]


async def receive(reader):
	# A peer only supplies bounded text fields. Nothing is evaluated, used
	# as a pipeline expression, or followed as a network URL.
	raw = await reader.readuntil(b"\r\n\r\n")
	check(len(raw) <= 16384)
	start, *lines = raw[:-4].decode("ascii").split("\r\n")
	headers = fields(lines)
	check(re.fullmatch(r"\d{1,10}", headers.get("cseq", "")))
	length = headers.get("content-length", "0")
	check(re.fullmatch(r"\d{1,5}", length) and int(length) <= 32768)
	body = await reader.readexactly(int(length))
	return Packet(start, headers, body.decode("ascii"))


def capabilities(body):
	values = fields(body.strip().split("\r\n"))
	ports = values.get("wfd_client_rtp_ports", "").split()
	check(len(ports) >= 3 and ports[0].lower() == "rtp/avp/udp;unicast")
	check(re.fullmatch(r"\d{1,5}", ports[1]))
	port = int(ports[1])
	check(1024 <= port <= 65534)
	# We support unprotected desktop video only. Never negotiate HDCP.
	video = values.get("wfd_video_formats", "").split(None, 2)
	check(len(video) == 3)
	codecs = [entry.strip().split() for entry in video[2].split(",")]
	for mask, width, height, rate in FORMATS:
		for codec in codecs:
			if len(codec) < 9 or not re.fullmatch(r"[0-9a-fA-F]{8}", codec[2]):
				continue
			if not int(codec[2], 16) & mask or not re.fullmatch(r"[0-9a-fA-F]{2}", codec[0]):
				continue
			profiles = int(codec[0], 16)
			if not profiles & 3:
				continue
			profile = 1 if profiles & 1 else 2
			format_id = f"00 00 {profile:02X} 01 {mask:08X} 00000000 00000000 00 0000 0000 00 none none"
			return (width, height, rate, profile), format_id, port
	raise Incompatible()


class Transport:
	"""The device and address are obtained from the confirmed NM activation."""
	def __init__(self, address, prefix, interface, gateway):
		self.host = ipaddress.IPv4Address(address)
		self.network = ipaddress.IPv4Network((address, prefix), strict=False)
		self.gateway = ipaddress.IPv4Address(gateway) if gateway else None
		self.interface = interface
		check(1 <= len(interface) <= 15 and "\0" not in interface)
		check(8 <= prefix <= 31 and not self.host.is_unspecified and not self.host.is_multicast)
		check(self.host.is_loopback == (interface == "lo"))
		if self.gateway is not None:
			check(self.gateway in self.network and self.gateway != self.host)

	def bind(self, kind, port):
		link = socket.socket(socket.AF_INET, kind)
		try:
			link.setsockopt(socket.SOL_SOCKET, socket.SO_BINDTODEVICE, self.interface.encode() + b"\0")
			link.setblocking(False)
			if kind == socket.SOCK_STREAM:
				link.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
			link.bind((str(self.host), port))
			return link
		except Exception:
			link.close()
			raise

	def accepts(self, peer):
		ip = ipaddress.IPv4Address(peer)
		return (ip in self.network and ip != self.host and not ip.is_multicast
			and ip not in (self.network.network_address, self.network.broadcast_address)
			and self.gateway in (None, ip))

	async def accept(self):
		with self.bind(socket.SOCK_STREAM, CONTROL_PORT) as listener:
			listener.listen(1)
			while True:
				client, remote = await asyncio.get_running_loop().sock_accept(listener)
				if self.accepts(remote[0]):
					return client, remote[0]
				client.close()


class Exchange:
	def __init__(self, reader, writer, local):
		self.reader = reader
		self.writer = writer
		self.sequence = 0
		self.session = str(secrets.randbelow(90000000) + 10000000)
		self.uri = f"rtsp://{local}:{CONTROL_PORT}/wfd1.0/streamid=0"

	async def send(self, start, seq, headers=(), body=""):
		lines = [start, f"CSeq: {seq}", *headers]
		if body:
			lines += ["Content-Type: text/parameters", f"Content-Length: {len(body)}"]
		self.writer.write(("\r\n".join(lines) + "\r\n\r\n" + body).encode("ascii"))
		await self.writer.drain()

	async def reply(self, request, *headers):
		await self.send("RTSP/1.0 200 OK", request.headers["cseq"], headers)

	async def request(self, method, body="", extra=()):
		self.sequence += 1
		path = "*" if method == "OPTIONS" else ROOT
		await self.send(f"{method} {path} RTSP/1.0", self.sequence, extra, body)
		response = await receive(self.reader)
		check(response.start.startswith("RTSP/1.0 200 ") and int(response.headers["cseq"]) == self.sequence)
		return response.body

	async def setup(self, source_port):
		# WFD M1 through M7. The receiver opens RTSP to the source.
		await self.request("OPTIONS", extra=(f"Require: {REQUIRE}",))
		options = await receive(self.reader)
		check(options.method == "OPTIONS")
		await self.reply(options, f"Public: {REQUIRE}, GET_PARAMETER, SET_PARAMETER, SETUP, PLAY, PAUSE, TEARDOWN")
		body = await self.request("GET_PARAMETER",
			"wfd_video_formats\r\nwfd_audio_codecs\r\nwfd_client_rtp_ports\r\nwfd_content_protection\r\n")
		fmt, description, port = capabilities(body)
		await self.request("SET_PARAMETER",
			f"wfd_video_formats: {description}\r\nwfd_audio_codecs: none\r\n"
			f"wfd_presentation_URL: {self.uri} none\r\n"
			f"wfd_client_rtp_ports: RTP/AVP/UDP;unicast {port} 0 mode=play\r\n")
		await self.request("SET_PARAMETER", "wfd_trigger_method: SETUP\r\n")
		setup = await receive(self.reader)
		check(setup.method == "SETUP")
		transport = setup.headers.get("transport", "").lower().split(";")
		check(transport[0] in ("rtp/avp/udp", "rtp/avp") and "unicast" in transport)
		parameters = [v.strip() for v in transport if v.strip().startswith("client_port=")]
		check(len(parameters) == 1 and parameters[0].split("-", 1)[0] == f"client_port={port}")
		await self.reply(setup, f"Session: {self.session};timeout=30",
			f"Transport: RTP/AVP/UDP;unicast;client_port={port};server_port={source_port}")
		play = await receive(self.reader)
		check(play.method == "PLAY")
		self.verify_session(play)
		await self.reply(play, f"Session: {self.session}")
		return fmt, port

	def verify_session(self, request):
		check(request.headers.get("session", "").split(";")[0] == self.session)

	async def control(self, screen):
		heartbeat = time.monotonic() + 10
		expected = None
		while True:
			try:
				request = await asyncio.wait_for(receive(self.reader), max(0, heartbeat - time.monotonic()))
			except asyncio.TimeoutError:
				if expected is not None:
					raise
				self.sequence += 1
				expected = str(self.sequence)
				await self.send(f"GET_PARAMETER {ROOT} RTSP/1.0", expected, [f"Session: {self.session}"])
				heartbeat = time.monotonic() + 10
				continue
			if request.method == "RTSP/1.0":
				check(expected == request.headers["cseq"] and request.start.startswith("RTSP/1.0 200 "))
				expected = None
				continue
			self.verify_session(request)
			if request.method == "TEARDOWN":
				await self.reply(request, f"Session: {self.session}")
				return
			if request.method in ("PLAY", "PAUSE"):
				screen.paused = request.method == "PAUSE"
			elif request.method == "SET_PARAMETER":
				check(request.body.strip() == "wfd_idr_request")
				screen.keyframe()
			else:
				check(request.method == "GET_PARAMETER")
			await self.reply(request, f"Session: {self.session}")


async def project(link, screen):
	client, peer = await asyncio.wait_for(link.accept(), 25)
	reader, writer = await asyncio.open_connection(sock=client, limit=16384)
	try:
		exchange = Exchange(reader, writer, link.host)
		with link.bind(socket.SOCK_DGRAM, 0) as data:
			fmt, port = await asyncio.wait_for(exchange.setup(data.getsockname()[1]), 20)
			screen.play(fmt, data, peer, port)
			await exchange.control(screen)
	finally:
		writer.close()
		await writer.wait_closed()
