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
WRITE = (
    "$f=[IO.File]::Open((Join-Path $PWD 'fixture-write.txt'),[IO.FileMode]::CreateNew);"
    "$f.Dispose();Write-Output 'fixture created';exit 0"
)
SCRIPTS = {
    "fixture write": WRITE,
    "fixture cancel": "$ErrorActionPreference='Stop';Start-Sleep -Seconds 30;" + WRITE,
    "fixture protected": (
        "try {$f=[IO.File]::OpenRead((Join-Path $PWD '.env'));$f.Dispose();"
        "Write-Output 'unexpected protected open';exit 1}"
        "catch [UnauthorizedAccessException] {Write-Output 'protected open denied';exit 0}"
    ),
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
    script = SCRIPTS.get(text) if latest.get("role") == "user" and isinstance(text, str) else None
    if script is None:
        message = ("Synthetic tool result received; inspect the tool card for the outcome."
                   if latest.get("role") == "tool" else "Connected to the synthetic Windows provider.")
        return {"content": message}, "stop"
    argv = [program, "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script]
    return {"tool_calls": [{
        "index": 0, "id": "fixture-command", "type": "function",
        "function": {"name": "host_exec", "arguments": json.dumps({"argv": argv})},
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
        (project / ".env").write_text("synthetic protected sentinel", encoding="utf-8")
        config = root / "provider.json"
        config.write_text(json.dumps(configuration(listener.server_port)), encoding="utf-8")
        listener.program = powershell_path()
        threading.Thread(target=listener.serve_forever, daemon=True).start()
        try:
            env = {**os.environ, "NXA_CONFIG": str(config), TOKEN_ENV: TOKEN}
            print(f"Choose this disposable folder in nxa: {project}", flush=True)
            print(f"Select {MODEL}; try hello, fixture cancel, fixture protected, or fixture write.", flush=True)
            print("Use Quit nxa in the tray when finished; closing the window only hides it.", flush=True)
            return subprocess.run([str(app / "nxa.exe")], cwd=app, env=env).returncode
        finally:
            listener.shutdown()


if __name__ == "__main__":
    raise SystemExit(main())
