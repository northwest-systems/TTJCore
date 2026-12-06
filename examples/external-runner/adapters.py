"""コーディングエージェント CLI と検証コマンドのアダプター。"""
from __future__ import annotations

import json
import os
import shlex
import subprocess
import tempfile
from pathlib import Path
from typing import Any, Mapping, Sequence

from runner import (
    AgentAdapter, AgentError, AgentOutcome, StageSpec, SubprocessAgentAdapter,
    VerifierAdapter, VerifyOutcome,
)


OUTCOME_JSON_SCHEMA = {
    "type": "object",
    "additionalProperties": False,
    "required": ["result", "artifacts", "findings", "blocked_question"],
    "properties": {
        "result": {"type": "string"},
        "artifacts": {"type": "array", "items": {"type": "string"}},
        "findings": {
            "type": "array",
            "items": {
                "type": "object",
                "additionalProperties": False,
                "required": ["kind", "summary", "paths"],
                "properties": {
                    "kind": {"type": "string", "enum": ["issue", "proposal"]},
                    "summary": {"type": "string"},
                    "detail": {"type": "string"},
                    "paths": {"type": "array", "items": {"type": "string"}},
                },
            },
        },
        "blocked_question": {"type": ["string", "null"]},
    },
}
SCHEMA_JSON = json.dumps(OUTCOME_JSON_SCHEMA, ensure_ascii=False, separators=(",", ":"))

MODEL_ALIASES = {
    "codex": {"luna": "gpt-6-luna", "sol": "gpt-6.2-sol"},
    "claude": {"haiku": "haiku", "opus": "opus"},
    "agy": {
        "sonnet": "claude-sonnet-5-5-medium",
        "opus": "claude-opus-5-5-high",
        "neon": "gemini-4-neon-high",
        "carbon": "gemini-4-carbon-medium",
    },
}
PRESETS = {
    "codex": {
        "agent": "codex:luna", "escalation": "codex:sol",
        "description": "Codex CLI で実装と上位対応を実行",
        "quota_note": "Codex の利用枠",
    },
    "claude": {
        "agent": "claude:haiku", "escalation": "claude:opus",
        "description": "Claude Code CLI で実装と上位対応を実行",
        "quota_note": "Claude Code の利用枠",
    },
    "agy": {
        "agent": "agy:sonnet", "escalation": "agy:neon",
        "description": "agy CLI で Claude から Gemini に切り替え",
        "quota_note": "担当は Claude & GPT 枠、上位は Gemini Neon 枠",
    },
}


def build_agent_prompt(brief_text: str, stage_spec: StageSpec) -> str:
    return (
        f"{brief_text}\n\n"
        f"ステージ「{stage_spec.title}」を作業ブリーフの範囲内で実施してください。\n"
        "Do not invoke the ttjcore CLI. The runner records progress and outcomes.\n"
        "If requirements are ambiguous, stop and put your question in blocked_question. "
        "Otherwise set blocked_question to null.\n"
        "Record out-of-scope discoveries in findings and leave them untouched.\n"
        "Return only a JSON object matching this schema, with no Markdown fences:\n"
        f"{SCHEMA_JSON}"
    )


def _matches_schema(value: Any, schema: Mapping[str, Any]) -> bool:
    """このファイルの出力スキーマで使うキーワードを検証する。"""
    kind = schema["type"]
    if kind == "object":
        properties = schema["properties"]
        return (isinstance(value, dict) and set(schema["required"]) <= value.keys()
                and value.keys() <= properties.keys()
                and all(_matches_schema(item, properties[key]) for key, item in value.items()))
    if kind == "array":
        return isinstance(value, list) and all(_matches_schema(item, schema["items"]) for item in value)
    if kind == ["string", "null"] and value is None:
        return True
    return isinstance(value, str) and ("enum" not in schema or value in schema["enum"])


def parse_outcome_json(raw_text: str) -> AgentOutcome:
    """通常の JSON や Markdown フェンス内の JSON から最後の有効な応答を得る。"""
    decoder = json.JSONDecoder()
    try:
        data = decoder.decode(raw_text.strip().removeprefix("\ufeff").strip())
    except json.JSONDecodeError:
        pass
    else:
        if _matches_schema(data, OUTCOME_JSON_SCHEMA):
            return AgentOutcome(**data)
        raise AgentError("Agent output did not match the outcome JSON schema")

    offset = 0
    outcome = None
    while (start := raw_text.find("{", offset)) >= 0:
        try:
            data, offset = decoder.raw_decode(raw_text, start)
        except json.JSONDecodeError:
            offset = start + 1
            continue
        if _matches_schema(data, OUTCOME_JSON_SCHEMA):
            outcome = AgentOutcome(**data)
    if outcome is None:
        raise AgentError("Agent output did not match the outcome JSON schema")
    return outcome


def _payload_outcome(value: Any) -> AgentOutcome | None:
    if _matches_schema(value, OUTCOME_JSON_SCHEMA):
        return AgentOutcome(**value)
    if isinstance(value, str):
        try:
            return parse_outcome_json(value)
        except AgentError:
            return None
    return None


class _CliAgentAdapter(AgentAdapter):
    provider: str

    def __init__(self, model: str, workdir: str | os.PathLike[str],
                 binary: str | os.PathLike[str] | Sequence[str] | None = None,
                 *, timeout: float = 600.0):
        if binary is None:
            binary = os.environ.get(f"{self.provider.upper()}_BIN") or self.provider
        self.binary = [os.fspath(binary)] if isinstance(binary, (str, os.PathLike)) else list(binary)
        if not self.binary or not self.binary[0]:
            raise ValueError(f"{self.provider}: empty executable")
        if os.path.dirname(self.binary[0]):
            self.binary[0] = str(Path(self.binary[0]).resolve())
        self.model = model
        self.workdir = str(Path(workdir).resolve())
        self.timeout = timeout
        self.name = f"{self.provider}:{model}"

    def _run(self, command: list[str], payload: str) -> str:
        try:
            proc = subprocess.run(command, input=payload, capture_output=True, encoding="utf-8",
                                  cwd=self.workdir, timeout=self.timeout)
        except (OSError, subprocess.TimeoutExpired, UnicodeError) as exc:
            raise AgentError(f"{self.name}: {exc}") from exc
        if proc.returncode:
            diagnostics = (proc.stderr.strip() or proc.stdout.strip())[-1200:]
            raise AgentError(f"{self.name} exited {proc.returncode}: {diagnostics}")
        return proc.stdout


class CodexAgentAdapter(_CliAgentAdapter):
    provider = "codex"

    def __init__(self, model: str, workdir: str | os.PathLike[str],
                 binary: str | os.PathLike[str] | Sequence[str] | None = None,
                 *, sandbox: str | None = None, timeout: float = 600.0):
        super().__init__(model, workdir, binary, timeout=timeout)
        self.sandbox = sandbox

    def command(self, schema_file: str = "<schema-file>", out_file: str = "<out-file>") -> list[str]:
        approval = ["--approve-for-me"] if self.sandbox is None else ["-s", self.sandbox]
        return [*self.binary, "exec", "-C", self.workdir, "-m", self.model, *approval,
                "--output-schema", schema_file, "-o", out_file, "-"]

    def implement(self, brief_text: str, stage_spec: StageSpec) -> AgentOutcome:
        prompt = build_agent_prompt(brief_text, stage_spec)
        with tempfile.TemporaryDirectory(prefix="external-codex-") as directory:
            schema_file = Path(directory) / "schema.json"
            out_file = Path(directory) / "outcome.json"
            schema_file.write_text(SCHEMA_JSON, encoding="utf-8")
            stdout = self._run(self.command(str(schema_file), str(out_file)), prompt)
            try:
                return parse_outcome_json(out_file.read_text(encoding="utf-8"))
            except (FileNotFoundError, UnicodeError, AgentError):
                return parse_outcome_json(stdout)


class ClaudeAgentAdapter(_CliAgentAdapter):
    provider = "claude"

    def __init__(self, model: str, workdir: str | os.PathLike[str],
                 binary: str | os.PathLike[str] | Sequence[str] | None = None,
                 *, permission_mode: str = "acceptEdits", timeout: float = 600.0):
        super().__init__(model, workdir, binary, timeout=timeout)
        self.permission_mode = permission_mode

    def command(self) -> list[str]:
        return [*self.binary, "-p", "--model", self.model, "--output-format", "json",
                "--json-schema", SCHEMA_JSON, "--permission-mode", self.permission_mode]

    def implement(self, brief_text: str, stage_spec: StageSpec) -> AgentOutcome:
        stdout = self._run(self.command(), build_agent_prompt(brief_text, stage_spec))
        try:
            data = json.loads(stdout)
        except json.JSONDecodeError:
            return parse_outcome_json(stdout)
        if _matches_schema(data, OUTCOME_JSON_SCHEMA):
            return AgentOutcome(**data)
        if isinstance(data, dict):
            structured = data.get("structured_output")
            payload = structured if structured is not None else data.get("result")
            if (outcome := _payload_outcome(payload)) is not None:
                return outcome
        raise AgentError(f"{self.name}: output did not match the outcome JSON schema")


def _content_text(content: Any) -> str:
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "".join(_content_text(block) for block in content)
    if isinstance(content, dict):
        text = content.get("text")
        if isinstance(text, str) and content.get("type") in (None, "text", "output_text", "text_delta"):
            return text
    return ""


def _parse_agy_stream(stdout: str) -> AgentOutcome:
    outcome = None
    chunks: list[str] = []
    for line in stdout.splitlines():
        try:
            event = json.loads(line)
        except json.JSONDecodeError:
            continue
        if not isinstance(event, dict):
            continue
        message = event.get("message")
        message = message if isinstance(message, dict) else {}
        event_kind = event.get("event", event.get("type"))
        role = message.get("role", event.get("role"))
        if role in ("user", "tool", "system") or event_kind in ("user", "tool_result", "tool_use", "system"):
            continue
        for payload in (event.get("structured_output"), message.get("structured_output"),
                        event.get("result"), event):
            if (candidate := _payload_outcome(payload)) is not None:
                outcome = candidate
                chunks.clear()
                break
        else:
            candidate = None
        if candidate is not None:
            continue
        delta = event.get("delta")
        text = (_content_text(message.get("content")) or _content_text(delta)
                or _content_text(event.get("content")) or _content_text(event.get("text")))
        if text:
            chunks.append(text)
            candidate = _payload_outcome(text)
            if candidate is None and "}" in text:
                candidate = _payload_outcome("".join(chunks))
            if candidate is not None:
                outcome = candidate
                chunks.clear()
    if outcome is None:
        raise AgentError("agy stream did not contain a valid outcome")
    return outcome


class AgyAgentAdapter(_CliAgentAdapter):
    provider = "agy"

    def __init__(self, model: str, workdir: str | os.PathLike[str],
                 binary: str | os.PathLike[str] | Sequence[str] | None = None,
                 *, mode: str = "accept-edits", skip_permissions: bool = True, timeout: float = 600.0):
        super().__init__(model, workdir, binary, timeout=timeout)
        self.mode = mode
        self.skip_permissions = skip_permissions

    def command(self, schema_file: str = "<schema-file>") -> list[str]:
        permission = ["--dangerously-skip-permissions"] if self.skip_permissions else []
        return [*self.binary, "--input-format", "stream-json", "--output-format", "stream-json",
                "--mode", self.mode, *permission, "--model", self.model, "--json-schema", schema_file]

    def implement(self, brief_text: str, stage_spec: StageSpec) -> AgentOutcome:
        prompt = build_agent_prompt(brief_text, stage_spec)
        payload = json.dumps({"event": "user", "message": {"content": prompt}}, ensure_ascii=False) + "\n"
        with tempfile.TemporaryDirectory(prefix="external-agy-") as directory:
            schema_file = Path(directory) / "schema.json"
            schema_file.write_text(SCHEMA_JSON, encoding="utf-8")
            return _parse_agy_stream(self._run(self.command(str(schema_file)), payload))


class CommandVerifierAdapter(VerifierAdapter):
    def __init__(self, command: str | Sequence[str], default_cwd: str | os.PathLike[str] | None = None):
        self.command = command if isinstance(command, str) else list(command)
        self.default_cwd = default_cwd

    def verify(self, work_summary: Mapping[str, Any], diff_or_workspace: str | None) -> VerifyOutcome:
        proc = subprocess.run(self.command, shell=isinstance(self.command, str),
                              cwd=diff_or_workspace or self.default_cwd, capture_output=True,
                              encoding="utf-8", errors="replace")
        if proc.returncode == 0:
            return VerifyOutcome(passed=True)
        return VerifyOutcome(passed=False, missing=[f"検証コマンド失敗 (exit {proc.returncode})"],
                             feedback=(proc.stdout + proc.stderr)[-1200:])


def _split_command(command: str) -> list[str]:
    if os.name != "nt":
        return shlex.split(command)
    # Windows の引数規則でパスのバックスラッシュと引用符を扱う。
    import ctypes
    from ctypes import wintypes

    shell = ctypes.WinDLL("shell32", use_last_error=True)
    split = shell.CommandLineToArgvW
    split.argtypes = (wintypes.LPCWSTR, ctypes.POINTER(ctypes.c_int))
    split.restype = ctypes.POINTER(wintypes.LPWSTR)
    free = ctypes.WinDLL("kernel32").LocalFree
    free.argtypes = (wintypes.HLOCAL,)
    free.restype = wintypes.HLOCAL
    argc = ctypes.c_int()
    argv = split(f"external-runner {command}", ctypes.byref(argc))
    if not argv:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        return argv[1:argc.value]
    finally:
        free(argv)


def resolve_agent_spec(spec: str, workdir: str | os.PathLike[str], *,
                       codex_sandbox: str | None = None
                       ) -> CodexAgentAdapter | ClaudeAgentAdapter | AgyAgentAdapter | SubprocessAgentAdapter:
    provider, _, value = spec.partition(":")
    value = value.strip()
    if not value or provider not in (*MODEL_ALIASES, "cmd"):
        raise ValueError(f"Invalid agent spec: {spec!r} (expected provider:model or cmd:command)")
    if provider == "cmd":
        command = _split_command(value)
        if not command or not command[0]:
            raise ValueError("cmd: requires an executable")
        if os.path.dirname(command[0]):
            command[0] = str((Path(workdir) / command[0]).resolve())
        return SubprocessAgentAdapter(command, name="cmd", cwd=str(workdir))
    model = MODEL_ALIASES[provider].get(value, value)
    if provider == "codex":
        return CodexAgentAdapter(model, workdir, sandbox=codex_sandbox)
    if provider == "claude":
        return ClaudeAgentAdapter(model, workdir)
    return AgyAgentAdapter(model, workdir)
