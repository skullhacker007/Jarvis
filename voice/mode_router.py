"""
Fast, deterministic local Mode Router for JARVIS Voice Pipeline.
No LLM calls. Supports 'command' and 'discussion' modes.
Defaults to 'discussion' when uncertain. Explicit overrides take priority.
Logs every transcript and mode decision to data/logs/voice_mode_router.jsonl.
"""

import json
import os
import re
import time
from dataclasses import dataclass, asdict
from pathlib import Path

PROJECT_ROOT = Path(__file__).resolve().parent.parent
LOG_PATH = PROJECT_ROOT / "data" / "logs" / "voice_mode_router.jsonl"

_EXPLICIT_COMMAND_OVERRIDE_RE = re.compile(
    r"^(?:switch\s+to\s+|enter\s+|set\s+|use\s+|enable\s+)?command\s+mode(?:\s*[:,-]\s*(.*))?$",
    re.IGNORECASE,
)
_EXPLICIT_DISCUSSION_OVERRIDE_RE = re.compile(
    r"^(?:switch\s+to\s+|enter\s+|set\s+|use\s+|enable\s+)?(?:discussion|chat|conversation)\s+mode(?:\s*[:,-]\s*(.*))?$",
    re.IGNORECASE,
)

# Fast-path local commands that skip the LLM entirely
_GREETING_RE = re.compile(
    r"^(?:hi|hello|hey|good\s+(?:morning|afternoon|evening)|how\s+are\s+you|greetings)(?:\s+jarvis)?[.!?]*$",
    re.IGNORECASE,
)
_STOP_RE = re.compile(
    r"^(?:jarvis[, ]+)?(?:sir[, ]+)?(?:stop|wait)(?:\s+(?:jarvis|sir))?[.!?]*$",
    re.IGNORECASE,
)
_TIME_DATE_RE = re.compile(
    r"^(?:what(?:\s+is|'s)?\s+(?:the\s+)?(?:current\s+)?time(?:\s+now)?|what\s+time(?:\s+is\s+it)?(?:\s+now)?|current\s+time|time\s+now|what(?:\s+is|'s)?\s+(?:the\s+|today's\s+)?(?:date|day)|what\s+(?:day|date)\s+is\s+(?:it|today)|today's\s+date)[.!?]*$",
    re.IGNORECASE,
)
_SIMPLE_LAUNCH_RE = re.compile(
    r"^(?:please\s+)?(?:open|launch|start|run)\s+(?P<app>[a-z0-9][a-z0-9 .+\-]{1,40})[.!?]*$",
    re.IGNORECASE,
)

# Broader deterministic Command Mode patterns
_COMMAND_VERBS_RE = re.compile(
    r"^(?:please\s+)?(?:"
    r"open|launch|start|run|close|quit|exit|kill|terminate|minimize|maximize|restore|snap|"
    r"play|pause|resume|skip|next\s+(?:track|song|tab|window)|prev(?:ious)?\s+(?:track|song|tab|window)|"
    r"navigate|go\s+(?:to|back|forward)|refresh|reload|new\s+tab|close\s+tab|"
    r"create|make|new\s+(?:file|folder|directory|document|tab|note)|"
    r"delete|remove|modify|edit|update|rename|save|"
    r"mute|unmute|volume|set\s+volume|turn\s+(?:up|down|on|off)|"
    r"screenshot|capture(?:\s+screen)?|record|stop\s+recording|scan|inspect|click|double\s+click|right\s+click|type|write|press|scroll|drag|move\s+mouse|fill\s+form|upload|download|list\s+windows|list\s+monitors|"
    r"call|dial|phone|ring|hang\s+up|end\s+call|"
    r"remember|recall|forget|undo|revert|redo|copy|paste|select\s+all|clipboard|"
    r"git\s+(?:status|commit|push|pull|branch|log)|"
    r"find\s+file|search\s+files?|lock\s+screen|sleep|shutdown|restart|"
    r"switch\s+to|focus\s+(?:window|app)?|show\s+desktop"
    r")\b",
    re.IGNORECASE,
)

_DISCUSSION_STRONG_RE = re.compile(
    r"^(?:why|how\s+(?:do|does|did|can|could|would|should|is|are)|"
    r"explain|describe|tell\s+me\s+(?:about|why|how)|"
    r"what\s+(?:do\s+you\s+think|is\s+the\s+difference|are\s+the\s+(?:pros|cons|benefits))|"
    r"compare|summarize|discuss|continue|go\s+on|tell\s+me\s+more|more\s+detail|elaborate)\b",
    re.IGNORECASE,
)


@dataclass
class ModeDecision:
    transcript: str
    mode: str  # "command" | "discussion"
    reason: str
    fast_path: str | None  # "greeting" | "time_date" | "launch_app" | None
    explicit_override: bool
    effective_text: str
    timestamp: float


class LocalModeRouter:
    def __init__(self, log_path: Path = LOG_PATH):
        self.log_path = log_path
        self.sticky_mode: str | None = None

    def classify(self, transcript: str) -> ModeDecision:
        raw = (transcript or "").strip()
        now = time.time()

        if not raw:
            dec = ModeDecision(raw, "discussion", "empty_fallback", None, False, raw, now)
            self._log(dec)
            return dec

        # 1. Explicit overrides take highest priority
        m_cmd = _EXPLICIT_COMMAND_OVERRIDE_RE.match(raw)
        if m_cmd:
            self.sticky_mode = "command"
            trailing = (m_cmd.group(1) or "").strip()
            dec = ModeDecision(raw, "command", "explicit_override_command", None, True, trailing or raw, now)
            self._log(dec)
            return dec

        m_disc = _EXPLICIT_DISCUSSION_OVERRIDE_RE.match(raw)
        if m_disc:
            self.sticky_mode = "discussion"
            trailing = (m_disc.group(1) or "").strip()
            dec = ModeDecision(raw, "discussion", "explicit_override_discussion", None, True, trailing or raw, now)
            self._log(dec)
            return dec

        # Allow clearing sticky mode with "auto mode"
        if re.match(r"^(?:auto|automatic|default)\s+mode[.!?]*$", raw, re.IGNORECASE):
            self.sticky_mode = None
            dec = ModeDecision(raw, "discussion", "reset_sticky_mode", None, True, raw, now)
            self._log(dec)
            return dec

        # 2. Fast-path local commands (skip LLM); greetings go to conversation model
        if _STOP_RE.match(raw):
            dec = ModeDecision(raw, "command", "fast_path_stop", "stop", False, raw, now)
            self._log(dec)
            return dec

        if _GREETING_RE.match(raw):
            dec = ModeDecision(raw, "discussion", "greeting_discussion", None, False, raw, now)
            self._log(dec)
            return dec

        if _TIME_DATE_RE.match(raw):
            dec = ModeDecision(raw, "command", "fast_path_time_date", "time_date", False, raw, now)
            self._log(dec)
            return dec

        if _SIMPLE_LAUNCH_RE.match(raw):
            dec = ModeDecision(raw, "command", "fast_path_launch_app", "launch_app", False, raw, now)
            self._log(dec)
            return dec

        # 3. Respect sticky override if user locked a mode (unless clearly overridden above)
        if self.sticky_mode in ("command", "discussion"):
            dec = ModeDecision(raw, self.sticky_mode, f"sticky_{self.sticky_mode}", None, False, raw, now)
            self._log(dec)
            return dec

        # 4. Discussion indicators take precedence over ambiguous verbs
        if _DISCUSSION_STRONG_RE.match(raw):
            dec = ModeDecision(raw, "discussion", "discussion_rule_match", None, False, raw, now)
            self._log(dec)
            return dec

        # 5. Deterministic command verb match (bare verbs like "close" or "open" without a target stay discussion)
        if _COMMAND_VERBS_RE.match(raw) and not re.match(r"^(?:please\s+)?(?:open|launch|start|close|kill|terminate|focus)\s*[.!?]*$", raw, re.IGNORECASE):
            dec = ModeDecision(raw, "command", "command_verb_match", None, False, raw, now)
            self._log(dec)
            return dec

        # 6. Default when uncertain -> Discussion
        dec = ModeDecision(raw, "discussion", "uncertain_default_discussion", None, False, raw, now)
        self._log(dec)
        return dec

    def _log(self, decision: ModeDecision):
        try:
            self.log_path.parent.mkdir(parents=True, exist_ok=True)
            with open(self.log_path, "a", encoding="utf-8") as f:
                f.write(json.dumps(asdict(decision), ensure_ascii=False) + "\n")
        except Exception:
            pass
