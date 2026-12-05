#!/usr/bin/env python3
"""Run the packaged Windows app with a disposable loopback-only provider."""

import argparse
import ctypes
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading


MODEL = "nxa-windows-fixture"
TOKEN = "synthetic-nxa-local-fixture"
TOKEN_ENV = "NXA_WINDOWS_FIXTURE_TOKEN"
MAX_REQUEST = 1024 * 1024


def create_marker(filename):
    return (
        f"$f=[IO.File]::Open((Join-Path $PWD '{filename}'),[IO.FileMode]::CreateNew);"
        "$f.Dispose();"
    )


SCRIPTS = {
    "fixture write": (
        "$ErrorActionPreference='Stop';" + create_marker("fixture-write.txt")
        + "Write-Output 'fixture created';exit 0"
    ),
    "fixture cancel": (
        "$ErrorActionPreference='Stop';" + create_marker("fixture-cancel-ready.txt")
        + "Start-Sleep -Seconds 30;" + create_marker("fixture-cancel-late.txt") + "exit 0"
    ),
    "fixture protected": (
        "try {$f=[IO.File]::OpenRead((Join-Path $PWD '.env'));$f.Dispose();"
        "Write-Output 'unexpected protected open';exit 1}"
        "catch [UnauthorizedAccessException] {Write-Output 'protected open denied';exit 0}"
    ),
}
CREATE_FILE = "fixture-native-write.txt"
CREATE_TEXT = "synthetic native write\n"
OVERWRITE_TEXT = "this must never replace the original\n"
SEARCH_TEXT = "synthetic searchable sentinel"
EXAMPLE_FILE = "fixture-example.txt"
IMAGE_FILE = "fixture-image.svg"
IMAGE = (
    '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24">'
    '<rect width="24" height="24" fill="green"/></svg>'
)
FILE_REQUESTS = {
    "fixture create": CREATE_TEXT,
    "fixture overwrite": OVERWRITE_TEXT,
}


def reply(payload, program):
    messages = payload.get("messages")
    if payload.get("model") != MODEL or not isinstance(messages, list):
        raise ValueError("expected the synthetic Chat Completions model")
    latest = next((
        message for message in reversed(messages)
        if isinstance(message, dict) and message.get("role") in ("user", "tool")
    ), {})
    text = latest.get("content")
    prompt = text if latest.get("role") == "user" and isinstance(text, str) else None
    if prompt in FILE_REQUESTS:
        name = "host_write"
        arguments = {"path": CREATE_FILE, "content": FILE_REQUESTS[prompt]}
    elif prompt == "fixture search":
        name = "host_search"
        arguments = {"path": ".", "query": SEARCH_TEXT}
    elif prompt == "fixture image":
        return {"content": f"![Synthetic project image]({IMAGE_FILE})"}, "stop"
    elif prompt in SCRIPTS:
        name = "host_exec"
        arguments = {"argv": [program, "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", SCRIPTS[prompt]]}
    else:
        message = ("Synthetic tool result received; inspect the tool card for the outcome."
                   if latest.get("role") == "tool" else "Connected to the synthetic Windows provider.")
        return {"content": message}, "stop"

    offered = payload.get("tools")
    if not isinstance(offered, list) or not any(
        isinstance(tool, dict)
        and isinstance(tool.get("function"), dict)
        and tool["function"].get("name") == name
        for tool in offered
    ):
        return {"content": f"The server did not offer {name} to the synthetic provider."}, "stop"
    return {"tool_calls": [{
        "index": 0, "id": f"fixture-{len(messages)}", "type": "function",
        "function": {"name": name, "arguments": json.dumps(arguments)},
    }]}, "tool_calls"


class Provider(BaseHTTPRequestHandler):
    def setup(self):
        self.request.settimeout(10)
        super().setup()

    def log_message(self, *args):
        pass  # Never log request paths, bodies, credentials, or tool results.

    def do_POST(self):
        if self.path != "/v1/chat/completions":
            self.send_error(404)
            return
        if self.headers.get("Authorization") != f"Bearer {TOKEN}":
            self.send_error(401)
            return
        try:
            size = int(self.headers.get("Content-Length", "0"))
            if not 0 < size <= MAX_REQUEST:
                raise ValueError("invalid request length")
            payload = json.loads(self.rfile.read(size))
            if not isinstance(payload, dict):
                raise ValueError("invalid payload")
            delta, finish = reply(payload, self.server.program)
        except (OSError, ValueError):
            self.send_error(400)
            return
        frames = [
            {"delta": {"role": "assistant", **delta}, "finish_reason": None},
            {"delta": {}, "finish_reason": finish},
        ]
        body = "".join(
            "data: " + json.dumps({"id": "fixture-reply", "choices": [{"index": 0, **frame}]}) + "\n\n"
            for frame in frames
        ) + "data: [DONE]\n\n"
        data = body.encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def configuration(port):
    return {
        "revision": 2,
        "providers": [{
            "id": "windows-fixture", "display_name": "Local Windows fixture",
            "adapter": "direct", "protocol": "chat_completions",
            "endpoint": f"http://127.0.0.1:{port}/v1",
            "credential": {"env": TOKEN_ENV}, "default_model": MODEL,
        }],
        "models": [{"id": MODEL, "provider": "windows-fixture", "name": MODEL}],
    }


def powershell_path():
    buffer = ctypes.create_unicode_buffer(260)
    length = ctypes.windll.kernel32.GetSystemDirectoryW(buffer, len(buffer))
    if not 0 < length < len(buffer):
        raise OSError("Windows system directory is unavailable")
    return str(Path(buffer.value) / r"WindowsPowerShell\v1.0\powershell.exe")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app_directory", type=Path, help="trusted extracted folder with both NXA executables")
    parser.add_argument("--relaunch", action="store_true", help="reopen the same disposable checkout to check saved history")
    args = parser.parse_args()
    if os.name != "nt":
        parser.error("run the packaged app fixture on native Windows")
    app = args.app_directory.resolve(strict=True)
    if not all((app / name).is_file() for name in ("nxa.exe", "nxa-server.exe")):
        parser.error("expected the two packaged Windows executables")
    with (
        tempfile.TemporaryDirectory(prefix="nxa-desktop-fixture-") as temporary,
        ThreadingHTTPServer(("127.0.0.1", 0), Provider) as listener,
    ):
        root = Path(temporary)
        project = root / "project"
        project.mkdir()
        (project / ".env").write_text(SEARCH_TEXT, encoding="utf-8")
        (project / EXAMPLE_FILE).write_text(SEARCH_TEXT, encoding="utf-8")
        (project / IMAGE_FILE).write_text(IMAGE, encoding="utf-8")
        config = root / "provider.json"
        config.write_text(json.dumps(configuration(listener.server_port)), encoding="utf-8")
        listener.program = powershell_path()
        threading.Thread(target=listener.serve_forever, daemon=True).start()
        try:
            env = {**os.environ, "NXA_CONFIG": str(config), TOKEN_ENV: TOKEN}
            print(f"Choose this disposable folder in nxa: {project}", flush=True)
            print(f"Select {MODEL}; send hello to check the connection.", flush=True)
            print("Send fixture write in Read only (denied, no file), then in Auto in project (no approval, marker created).", flush=True)
            print("In Auto in project, try fixture protected and fixture cancel; see the Windows README.", flush=True)
            print(f"Use fixture create and fixture overwrite to check native host_write ({CREATE_FILE}).", flush=True)
            print("Send fixture search and fixture image; type @ to browse project files.", flush=True)
            print("Use Quit nxa in the tray when finished; closing the window only hides it.", flush=True)
            command = [str(app / "nxa.exe")]
            status = subprocess.run(command, cwd=app, env=env).returncode
            if status == 0 and args.relaunch:
                print(f"Reopen {project}; check the last saved thread opens automatically.", flush=True)
                status = subprocess.run(command, cwd=app, env=env).returncode
            return status
        finally:
            listener.shutdown()


if __name__ == "__main__":
    raise SystemExit(main())
