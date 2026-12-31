"""Protocol experiment for ADR 0068. Use test-codex-tools.sh, never an account."""

import json
import os
import signal
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

QUERY = "Otvor mi nedávny životopis."
REQUEST = "request_recent_cv"
SCHEMA = {"type": "object", "properties": {}, "additionalProperties": False}
TOOL = dict(name=REQUEST, description="Request one local metadata review.", inputSchema=SCHEMA)
MARKER = "REVIEW_LOCALLY"
BLOCKED = "shell_tool unified_exec hooks plugins apps memories multi_agent browser_use computer_use skill_search view_image image_generation goals request_permissions_tool"


def require(condition):
	if not condition:
		raise RuntimeError("The offline Codex trial cannot verify its boundary")


def mcp_server():
	# Advertise two tools. The allowlist must remove the second one.
	for line in sys.stdin:
		message = json.loads(line)
		if "id" not in message:
			continue
		method = message["method"]
		if method == "initialize":
			result = dict(protocolVersion=message["params"]["protocolVersion"],
				capabilities={"tools": {}}, serverInfo={"name": "sample", "version": "1"})
		elif method == "tools/list":
			result = {"tools": [TOOL, dict(TOOL, name="unused_sample")]}
		elif method == "tools/call":
			Path("/tmp/unexpected-call").touch()
			raise RuntimeError("A denied request reached the server")
		else:
			result = {}
		print(json.dumps(dict(jsonrpc="2.0", id=message["id"], result=result)), flush=True)


class Model(BaseHTTPRequestHandler):
	"""Only the private loopback interface is available in this namespace."""

	def log_message(self, *args):
		pass

	def event(self, name, **values):
		body = json.dumps(dict(type=name, **values))
		self.wfile.write(f"event: {name}\ndata: {body}\n\n".encode())
		self.wfile.flush()

	def do_POST(self):
		require(self.path == "/v1/responses" and not self.headers.get("Authorization"))
		size = int(self.headers["Content-Length"])
		require(0 < size < 512 * 1024)
		data = self.rfile.read(size)
		request = json.loads(data)
		self.server.requests.append(request)
		index = len(self.server.requests)
		require(index <= 2)
		self.send_response(200)
		self.send_header("Content-Type", "text/event-stream")
		self.end_headers()
		response = dict(id=f"resp_{index}")
		self.event("response.created", response=dict(response, status="in_progress"))
		if index == 1 and self.server.mode != "exec":
			item = dict(type="function_call", name=REQUEST, arguments="{}",
				call_id="call_test", id="fc_1", status="completed")
			if self.server.mode == "mcp":
				item["namespace"] = "mcp__cv"
		else:
			item = dict(type="message", role="assistant", id="msg_final", status="completed",
				content=[dict(type="output_text", text="DONE")])
		self.event("response.output_item.added", output_index=0, item=item)
		self.event("response.output_item.done", output_index=0, item=item)
		self.event("response.completed", response=dict(response, status="completed", output=[item],
			usage=dict(input_tokens=8, output_tokens=5, total_tokens=13)))


def client(mode, executable="/opt/codex"):
	if mode == "mcp":
		# Only the comparison needs a second Python interpreter. Still in the
		# outer private environment. Never used for a Focus request.
		return ["/opt/codex"]
	# The static client gets only its executable, empty storage, a private
	# process table and the *outer* namespace's isolated loopback.
	return ["/usr/bin/bwrap", "--unshare-all", "--share-net", "--die-with-parent",
		"--unshare-user", "--disable-userns", "--hostname", "example",
		"--new-session", "--clearenv", "--ro-bind", executable, "/bin/codex",
		"--dir", "/client", "--dir", "/client/codex", "--dir", "/tmp/task",
		"--proc", "/proc", "--dev", "/dev", "--setenv", "HOME", "/client",
		"--setenv", "CODEX_HOME", "/client/codex", "--setenv", "PATH", "/bin",
		"--chdir", "/tmp/task", "/bin/codex"]


def options(mode, port):
	params = [
		'model_provider="amelie"', 'model="gpt-5.4"', 'model_providers.amelie.name="Amelie test"',
		f'model_providers.amelie.base_url="http://127.0.0.1:{port}/v1"',
		'model_providers.amelie.wire_api="responses"', 'approval_policy="never"',
		'sandbox_mode="read-only"', 'web_search="disabled"', 'skills.include_instructions=false',
		'project_doc_max_bytes=0', 'analytics.enabled=false', 'check_for_update_on_startup=false',
	]
	if mode == "mcp":
		params += ['mcp_servers.cv.command="/usr/bin/python3"',
			'mcp_servers.cv.args=["-I","-u","/trial.py","server"]',
			'mcp_servers.cv.enabled_tools=["request_recent_cv"]', 'mcp_servers.cv.required=true']
	args = []
	for param in params:
		args.extend(["-c", param])
	for name in BLOCKED.split():
		args.extend(["--disable", name])
	return args


def send(process, **data):
	process.stdin.write(json.dumps(data) + "\n")
	process.stdin.flush()


def receive(process):
	line = process.stdout.readline(262145)
	require(0 < len(line) <= 262144)
	message = json.loads(line)
	require(message.get("method") != "error" and "error" not in message)
	return message


def rpc(process, number, method, **params):
	send(process, id=number, method=method, params=params)
	while True:
		message = receive(process)
		if "id" in message:
			require(message["id"] == number and "method" not in message)
			return message["result"]


def validate(method, params, thread, turn, called):
	return (not called and method == "item/tool/call" and isinstance(params, dict)
		and set(params) <= {"threadId", "turnId", "callId", "namespace", "tool", "arguments"}
		and params.get("threadId") == thread and params.get("turnId") == turn
		and params.get("tool") == REQUEST and params.get("namespace") is None
		and params.get("callId") == "call_test" and params.get("arguments") == {})


def check_rejections():
	sample = dict(threadId="thread", turnId="turn", tool=REQUEST, arguments={}, callId="call_test")
	def accepts(params, method="item/tool/call", called=False):
		return validate(method, params, "thread", "turn", called)

	require(accepts(sample))
	require(not accepts(sample, called=True))
	for method in ["item/commandExecution/requestApproval", "item/fileChange/requestApproval",
			"item/tool/requestUserInput", "mcpServer/elicitation/request"]:
		require(not accepts(sample, method=method))
	for patch in [dict(threadId="old"), dict(turnId="old"), dict(tool="shell"),
			dict(arguments={"path": "PRIVATE_SAMPLE.txt"}), dict(namespace="mcp__cv"),
			dict(callId="old"), dict(arguments=[]), dict(arguments=None), dict(extra=True)]:
		require(not accepts(dict(sample, **patch)))


def app_server(process, mode):
	rpc(process, 1, "initialize", clientInfo={"name": "amelie_trial", "version": "0.1"},
		capabilities={"experimentalApi": True})
	send(process, method="initialized")
	policy = "on-request" if mode == "mcp" else "never"
	start = rpc(process, 2, "thread/start", model="gpt-5.4", modelProvider="amelie",
		cwd="/tmp/task", sandbox="read-only", approvalPolicy=policy, ephemeral=True,
		baseInstructions="Request one local review.", dynamicTools=(
			[dict(TOOL, type="function")] if mode == "dynamic" else []))
	require(start["sandbox"] == {"type": "readOnly", "networkAccess": False})
	require(start["approvalPolicy"] == policy)
	thread = start["thread"]["id"]
	turn = rpc(process, 3, "turn/start", threadId=thread, input=[dict(type="text", text=QUERY)])["turn"]["id"]
	called = False
	while True:
		message = receive(process)
		method = message.get("method")
		params = message.get("params", {})
		if "id" in message:
			if mode == "mcp":
				require(not called and method == "mcpServer/elicitation/request" and params["serverName"] == "cv")
				reply = dict(action="decline")
			else:
				require(validate(method, params, thread, turn, called))
				# No search, approval, result or error crosses this boundary.
				reply = dict(contentItems=[dict(type="inputText", text=MARKER)], success=True)
			called = True
			send(process, id=message["id"], result=reply)
		elif method == "turn/completed":
			require(called and params["threadId"] == thread and params["turn"]["id"] == turn)
			require(params["turn"]["status"] == "completed")
			return


def check_dynamic(requests):
	# The CLI supplies the empty sandbox's context and developer instructions.
	# The only other user message must be the exact reviewed example.
	initial, follow_up = (request["input"] for request in requests)
	require(all(item["type"] == "message" and item["role"] in ("developer", "user")
		for item in initial))
	context, question = [item["content"] for item in initial if item["role"] == "user"]
	require(len(context) == 1 and context[0]["text"].startswith("<environment_context>")
		and "<cwd>/tmp/task</cwd>" in context[0]["text"])
	require(question == [dict(type="input_text", text=QUERY)])
	require(follow_up[:len(initial)] == initial)
	call, answer = follow_up[len(initial):]
	require(call["type"] == "function_call" and call["name"] == REQUEST
		and call["arguments"] == "{}" and call["call_id"] == "call_test")
	require(answer["type"] == "function_call_output" and answer["call_id"] == "call_test"
		and answer["output"] == MARKER)


def trial(mode):
	with ThreadingHTTPServer(("127.0.0.1", 0), Model) as stub:
		stub.mode = mode
		stub.requests = []
		threading.Thread(target=stub.serve_forever, daemon=True).start()
		opts = options(mode, stub.server_port)
		if mode == "exec":
			run = subprocess.run(client(mode) + ["exec", "--ephemeral", "--ignore-user-config",
				"--ignore-rules", "--skip-git-repo-check", "--sandbox", "read-only", "-c",
				'forced_login_method="chatgpt"', *opts, "-"], text=True, input=QUERY,
				capture_output=True, check=True, timeout=15)
			require(run.stdout.strip() == "DONE")
		else:
			with subprocess.Popen(client(mode) + ["app-server", "--stdio", *opts],
					stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
					text=True) as process:
				try:
					app_server(process, mode)
				finally:
					process.terminate()
		stub.shutdown()
		requests = stub.requests
	require(len(requests) == (1 if mode == "exec" else 2))
	for request in requests:
		raw = json.dumps(request, ensure_ascii=False)
		require(QUERY in raw)
		for private in ["PRIVATE_SAMPLE", "/home/", "/run/user/", "Ukážky", "Životopis – vzor",
				"CV – práca", "Résumé – projekt", "Ukážka A", "Ukážka B", "Ukážka C"]:
			require(private not in raw)
		tools = {t["name"]: t for t in request["tools"]}
		require(len(tools) == len(request["tools"]))
		allowed = {"request_user_input"}
		if mode == "dynamic":
			allowed.add(REQUEST)
		if mode == "mcp":
			allowed.update(["mcp__cv", "list_mcp_resources", "list_mcp_resource_templates", "read_mcp_resource"])
			require([t["name"] for t in tools["mcp__cv"]["tools"]] == [REQUEST])
		require(set(tools) == allowed)
	if mode == "dynamic":
		check_dynamic(requests)
	if mode == "mcp":
		require(not Path("/tmp/unexpected-call").exists())
		require("user rejected MCP tool call" in json.dumps(requests[1]["input"]))


def main():
	require(os.environ.get("HOME") == "/client" and sys.argv[0] == "/trial.py")
	require(not Path("/home").exists() and not Path("/run").exists())
	signal.alarm(40)
	if sys.argv[1:] == ["server"]:
		mcp_server()
		return
	os.makedirs("/tmp/task")
	os.chdir("/tmp/task")
	if sys.argv[1:] == ["request"]:
		trial("dynamic")
		print(REQUEST)
		return
	require(sys.argv[1:] == ["check"])
	check_rejections()
	Path("PRIVATE_SAMPLE.txt").write_text("PRIVATE_SAMPLE")
	subprocess.run(["cc", "-std=gnu11", "-static", "-Wall", "-Wextra", "-Werror",
		"/isolation.c", "-o", "/tmp/probe"], check=True, timeout=10)
	subprocess.run(client("dynamic", "/tmp/probe"), check=True, timeout=5,
		env=dict(os.environ, AMELIE_EXAMPLE_SECRET="synthetic"), stdin=subprocess.DEVNULL)
	for mode in ["exec", "dynamic", "mcp"]:
		trial(mode)
		print(mode, "passed")


if __name__ == "__main__":
	main()
