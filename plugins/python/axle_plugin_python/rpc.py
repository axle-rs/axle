import io
import json
import sys
from collections.abc import Callable
from typing import Any, TextIO

type Handler = Callable[[Any], Any]

PARSE_ERROR = -32_700
INVALID_REQUEST = -32_600
METHOD_NOT_FOUND = -32_601
FAILED = -32_000


def serve(handlers: dict[str, Handler], lines: TextIO, out: TextIO) -> None:
    def send(message: dict[str, Any]) -> None:
        out.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
        out.flush()

    for line in lines:
        if not line.strip():
            continue
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            send({"id": None, "error": {"code": PARSE_ERROR, "message": "the line is not JSON"}})
            continue
        if not isinstance(message, dict):
            error = {"code": INVALID_REQUEST, "message": "the message is not an object"}
            send({"id": None, "error": error})
            continue
        method = message.get("method")
        if method == "exit":
            return
        named = method if isinstance(method, str) else None
        handler = handlers.get(named) if named else None
        if "id" not in message:
            continue
        if handler is None:
            send(
                {
                    "id": message["id"],
                    "error": {
                        "code": METHOD_NOT_FOUND,
                        "message": f"the plugin can't answer {named or 'that'}",
                    },
                }
            )
            continue
        try:
            send({"id": message["id"], "result": handler(message.get("params"))})
        except Exception as error:
            send({"id": message["id"], "error": {"code": FAILED, "message": str(error)}})


def run(handlers: dict[str, Handler]) -> None:
    lines = io.TextIOWrapper(sys.stdin.buffer, encoding="utf-8")
    out = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", newline="\n")
    sys.stdout = sys.stderr
    serve(handlers, lines, out)
