"""Check native imports and evaluation in a fresh Lean language server."""

import asyncio
import json
import os
import signal
from collections.abc import Callable
from contextlib import suppress
from pathlib import Path
from typing import TypedDict


class _Diagnostic(TypedDict):
    severity: int
    message: str
    range: dict[str, dict[str, int]]


type Edit = Callable[[], tuple[str, str]]


async def _session(app: Path, env: dict[str, str], source: str, expected: str, edit: Edit | None) -> None:
    server = await asyncio.create_subprocess_exec(
        "lake",
        "serve",
        cwd=app,
        env=env,
        stdin=asyncio.subprocess.PIPE,
        stdout=asyncio.subprocess.PIPE,
        start_new_session=True,
    )
    reader, writer = server.stdout, server.stdin
    assert reader is not None
    assert writer is not None
    uri = (app / "Main.lean").as_uri()

    async def send(**fields: object) -> None:
        body = json.dumps({"jsonrpc": "2.0", **fields}, ensure_ascii=False).encode()
        writer.write(f"Content-Length: {len(body)}\r\n\r\n".encode() + body)
        await writer.drain()

    async def request(number: int, method: str, params: object, version: int = 1) -> list[_Diagnostic]:
        await send(id=number, method=method, params=params)
        diagnostics: list[_Diagnostic] = []
        while True:
            header = await reader.readuntil(b"\r\n\r\n")
            size = int(header.removeprefix(b"Content-Length: "))
            message = json.loads(await reader.readexactly(size))
            if message.get("method") == "client/registerCapability":
                await send(id=message["id"], result=None)
            elif message.get("method") == "textDocument/publishDiagnostics":
                update = message["params"]
                # Without incrementalDiagnosticSupport, each report replaces setup progress.
                if update["uri"] == uri and update.get("version") == version:
                    diagnostics = update["diagnostics"]
            elif "method" not in message and message.get("id") == number:
                if "error" in message:
                    raise RuntimeError(f"Lean request {method} failed\n{message['error']}")
                return diagnostics

    try:
        async with asyncio.timeout(120):
            await request(1, "initialize", {"processId": os.getpid(), "rootUri": app.as_uri(), "capabilities": {}})
            await send(method="initialized", params={})
            document = {"uri": uri, "version": 1, "languageId": "lean", "text": source}
            await send(method="textDocument/didOpen", params={"textDocument": document})
            wait = "textDocument/waitForDiagnostics"
            diagnostics = await request(2, wait, {"uri": uri, "version": 1})
            if edit is not None:
                _check_output(app, diagnostics, source, expected)
                source, expected = edit()
                changed = {"uri": uri, "version": 2}
                await send(
                    method="textDocument/didChange",
                    params={"textDocument": changed, "contentChanges": [{"text": source}]},
                )
                diagnostics = await request(3, wait, changed, version=2)
            await request(4, "shutdown", None)
            await send(method="exit")
    finally:
        # EOF lets Lean's watchdog shut down its separate worker session even on a failed request.
        writer.close()
        try:
            await asyncio.wait_for(server.communicate(), 10)
        except TimeoutError:
            with suppress(ProcessLookupError):
                os.killpg(server.pid, signal.SIGKILL)
            await asyncio.wait_for(server.communicate(), 5)
            raise
    if server.returncode:
        raise RuntimeError(f"lake serve exited with status {server.returncode}")
    _check_output(app, diagnostics, source, expected)


def evaluate(app: Path, env: dict[str, str], source: str, expected: str, *, edit: Edit | None = None) -> None:
    """Check #eval messages, optionally editing and checking again within the same open document."""
    try:
        asyncio.run(_session(app.resolve(), env, source, expected, edit))
    except TimeoutError as exc:
        raise RuntimeError(f"lake serve timed out in {app}") from exc
    except asyncio.IncompleteReadError as exc:
        raise RuntimeError(f"lake serve closed the connection unexpectedly in {app}") from exc


def _check_output(app: Path, diagnostics: list[_Diagnostic], source: str, expected: str) -> None:
    results: dict[int, list[str]] = {
        i: [] for i, line in enumerate(source.splitlines()) if line.lstrip().startswith("#eval")
    }
    for diagnostic in diagnostics:
        line = diagnostic["range"]["start"]["line"]
        if diagnostic["severity"] == 1:
            raise RuntimeError(f"Lean reported an error in {app / 'Main.lean'}:{line + 1}\n{diagnostic['message']}")
        if diagnostic["severity"] == 3 and line in results:
            results[line].append(diagnostic["message"].rstrip("\n"))
    actual = "\n".join(message for messages in results.values() for message in messages)
    if not results or not all(results.values()) or actual != expected:
        raise RuntimeError(f"expected #eval output {expected!r} in {app / 'Main.lean'}, got {actual!r}")
