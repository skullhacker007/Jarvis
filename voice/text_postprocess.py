"""
Transcript post-processing for JARVIS STT output.

Provides:
1. Filler-word removal (uh, um, erm, hmm, etc.) with punctuation cleanup.
2. Fuzzy custom-vocabulary correction using n-gram windows, Levenshtein
   distance, and Soundex phonetic matching (inspired by Handy's text.rs).
"""

from __future__ import annotations

import json
import os
import re
from pathlib import Path
from typing import Iterable

_FILLER_RE = re.compile(
    r"(?<!\w)(?:uh+|um+|uhm+|umm+|erm+|er+|ah+|hmm+|hm+|mhm+|uh-huh|mm-hmm)(?!\w)[,.\s]*",
    re.IGNORECASE,
)
_MULTI_SPACE_RE = re.compile(r"\s{2,}")
_EDGE_PUNCT_RE = re.compile(r"^([^\w]*)(.*?)([^\w]*)$")

_DEFAULT_VOCAB = ["Jarvis"]
_VOCAB_CACHE: dict[str, object] = {"mtime": None, "words": list(_DEFAULT_VOCAB)}


def _match_key(word: str) -> str:
    return "".join(ch.lower() for ch in word if ch.isalnum())


def _levenshtein(a: str, b: str) -> int:
    if a == b:
        return 0
    if not a:
        return len(b)
    if not b:
        return len(a)
    prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, start=1):
        curr = [i]
        for j, cb in enumerate(b, start=1):
            cost = 0 if ca == cb else 1
            curr.append(min(curr[j - 1] + 1, prev[j] + 1, prev[j - 1] + cost))
        prev = curr
    return prev[-1]


def _soundex(word: str) -> str:
    letters = [c.upper() for c in word if c.isascii() and c.isalpha()]
    if not letters:
        return ""
    mapping = {
        "B": "1", "F": "1", "P": "1", "V": "1",
        "C": "2", "G": "2", "J": "2", "K": "2", "Q": "2", "S": "2", "X": "2", "Z": "2",
        "D": "3", "T": "3",
        "L": "4",
        "M": "5", "N": "5",
        "R": "6",
    }
    first = letters[0]
    digits: list[str] = []
    prev_code = mapping.get(first, "")
    for ch in letters[1:]:
        code = mapping.get(ch, "")
        if code and code != prev_code:
            digits.append(code)
        prev_code = code
        if len(digits) == 3:
            break
    return (first + "".join(digits)).ljust(4, "0")


def _find_best_match(
    candidate_key: str,
    vocab_entries: list[tuple[str, str]],
    threshold: float = 0.30,
) -> tuple[str, float] | None:
    if not candidate_key or len(candidate_key) > 50 or not candidate_key.isascii():
        return None

    best_word: str | None = None
    best_score = float("inf")
    cand_len = len(candidate_key)

    for original, key in vocab_entries:
        key_len = len(key)
        max_len = max(cand_len, key_len)
        if abs(cand_len - key_len) > max(max_len * 0.25, 2.0):
            continue

        lev_score = _levenshtein(candidate_key, key) / max_len if max_len else 1.0
        phonetic = (
            candidate_key.isalpha()
            and key.isalpha()
            and _soundex(candidate_key) == _soundex(key)
        )
        score = lev_score * 0.5 if phonetic else lev_score
        if score <= threshold and score < best_score:
            best_score = score
            best_word = original

    if best_word is None:
        return None
    return best_word, best_score


def remove_filler_words(text: str) -> str:
    cleaned = _FILLER_RE.sub(" ", text)
    cleaned = re.sub(r"\s+([,.!?;:])", r"\1", cleaned)
    cleaned = _MULTI_SPACE_RE.sub(" ", cleaned).strip()
    return cleaned


def apply_custom_vocabulary(text: str, custom_words: Iterable[str]) -> str:
    tokens = text.split()
    if not tokens:
        return text

    vocab_entries: list[tuple[str, str]] = []
    seen_keys: set[str] = set()
    for word in custom_words:
        w = (word or "").strip()
        key = _match_key(w)
        if key and key.isascii() and key not in seen_keys:
            seen_keys.add(key)
            vocab_entries.append((w, key))

    if not vocab_entries:
        return text

    out: list[str] = []
    i = 0
    n = len(tokens)
    while i < n:
        matched = False
        # Try 3-gram, 2-gram, then 1-gram
        for span in (3, 2, 1):
            if i + span > n:
                continue
            window = tokens[i : i + span]
            cand_key = "".join(_match_key(tok) for tok in window)
            if not cand_key:
                continue
            hit = _find_best_match(cand_key, vocab_entries)
            if hit is not None:
                replacement, _ = hit
                lead = _EDGE_PUNCT_RE.match(window[0]).group(1) if _EDGE_PUNCT_RE.match(window[0]) else ""
                trail = _EDGE_PUNCT_RE.match(window[-1]).group(3) if _EDGE_PUNCT_RE.match(window[-1]) else ""
                out.append(f"{lead}{replacement}{trail}")
                i += span
                matched = True
                break
        if not matched:
            out.append(tokens[i])
            i += 1

    return " ".join(out)


def load_custom_vocabulary(project_root: str | Path | None = None) -> list[str]:
    words: list[str] = list(_DEFAULT_VOCAB)

    env_vocab = os.getenv("JARVIS_CUSTOM_VOCAB", "").strip()
    if env_vocab:
        words.extend(part.strip() for part in env_vocab.split(",") if part.strip())

    root = Path(project_root) if project_root else Path(__file__).resolve().parent.parent
    vocab_file = root / "data" / "custom_vocabulary.json"
    if vocab_file.is_file():
        try:
            mtime = vocab_file.stat().st_mtime
            if _VOCAB_CACHE["mtime"] != mtime:
                raw = json.loads(vocab_file.read_text(encoding="utf-8"))
                if isinstance(raw, list):
                    _VOCAB_CACHE["words"] = [str(x).strip() for x in raw if str(x).strip()]
                _VOCAB_CACHE["mtime"] = mtime
            words.extend(_VOCAB_CACHE["words"])  # type: ignore[arg-type]
        except Exception:
            pass

    return words


def postprocess_transcript(
    text: str,
    custom_words: Iterable[str] | None = None,
    project_root: str | Path | None = None,
) -> str:
    cleaned = remove_filler_words(text or "")
    if not cleaned:
        return ""
    vocab = list(custom_words) if custom_words is not None else load_custom_vocabulary(project_root)
    return apply_custom_vocabulary(cleaned, vocab)
