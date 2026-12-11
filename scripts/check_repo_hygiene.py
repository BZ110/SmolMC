#!/usr/bin/env python3
"""Lightweight repository hygiene check for SmolMC.

Scans tracked files (default) or staged files (--staged) for:
  - Credentials, private keys, and authentication tokens
  - Personal absolute filesystem paths (/Users/..., /home/..., C:\\Users\\...)
  - Agent session identifiers and conversation:// URIs
  - Internal agent temporary scratchpad paths (/tmp/claude-..., /private/tmp/claude-...)
  - Accidentally tracked private operational files or proprietary archives

Exit code 0 if clean, 1 if violations are found.
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys

FORBIDDEN_PATH_PREFIXES = (
    ".agent-state/",
    "scratchpad/",
    ".claude/",
    ".codex/",
    ".opencode/",
    "unz/",
)

FORBIDDEN_PATH_EXACT = {
    "unz.zip",
    "credentials.json",
    ".env",
}

FORBIDDEN_EXTENSIONS = (
    ".jar",
    ".mca",
    ".mcc",
    ".pem",
    ".key",
    ".p12",
    ".pfx",
    ".jks",
)

# Content rules: (rule_name, regex, optional allowlist regex)
CONTENT_RULES: list[tuple[str, re.Pattern[str], re.Pattern[str] | None]] = [
    (
        "private-key",
        re.compile(r"-----BEGIN (?:RSA |EC |OPENSSH |PGP |DSA )?PRIVATE KEY-----"),
        None,
    ),
    (
        "credential-token",
        re.compile(
            r"\b(?:ghp_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|"
            r"sk-[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}|"
            r"AIza[0-9A-Za-z\-_]{35}|xox[baprs]-[A-Za-z0-9-]{10,})\b"
        ),
        None,
    ),
    (
        "personal-abs-path",
        re.compile(
            r"(?:/Users/[A-Za-z0-9._-]+|/home/[A-Za-z0-9._-]+|"
            r"[A-Za-z]:\\Users\\[A-Za-z0-9._-]+)"
        ),
        re.compile(r"(?:/Users/<|/home/<|C:\\Users\\<|/Users/example|/home/example|/home/runner)"),
    ),
    (
        "conversation-uri",
        re.compile(r"conversation://[A-Za-z0-9._-]+"),
        None,
    ),
    (
        "agent-session-id",
        re.compile(r"\bses_[A-Za-z0-9]{8,}\b"),
        None,
    ),
    (
        "internal-agent-tmp",
        re.compile(r"(?:/private)?/tmp/claude-[0-9]+/"),
        None,
    ),
]

SELF_PATH = "scripts/check_repo_hygiene.py"


def git_files(repo_root: str, staged: bool) -> list[str]:
    if staged:
        cmd = ["git", "diff", "--cached", "--name-only", "--diff-filter=ACMR"]
    else:
        cmd = ["git", "ls-files"]
    out = subprocess.check_output(cmd, cwd=repo_root, text=True)
    return [line for line in out.splitlines() if line.strip()]


def check_path(rel_path: str) -> str | None:
    norm = rel_path.replace("\\", "/")
    for prefix in FORBIDDEN_PATH_PREFIXES:
        if norm.startswith(prefix):
            return f"forbidden private/operational path prefix ({prefix})"
    base = os.path.basename(norm)
    if norm in FORBIDDEN_PATH_EXACT or base in FORBIDDEN_PATH_EXACT:
        return f"forbidden local/proprietary file ({base})"
    if base.startswith(".env.") and not base.endswith(".example"):
        return f"forbidden environment file ({base})"
    lower = norm.lower()
    for ext in FORBIDDEN_EXTENSIONS:
        if lower.endswith(ext):
            return f"forbidden archive/key extension ({ext})"
    return None


def main() -> int:
    parser = argparse.ArgumentParser(description="SmolMC repository hygiene check")
    parser.add_argument(
        "--staged",
        action="store_true",
        help="Check only staged files (suitable for git pre-commit hooks)",
    )
    args = parser.parse_args()

    repo_root = subprocess.check_output(
        ["git", "rev-parse", "--show-toplevel"], text=True
    ).strip()
    files = git_files(repo_root, staged=args.staged)

    violations: list[str] = []

    for rel in files:
        path_err = check_path(rel)
        if path_err:
            violations.append(f"{rel}: [path] {path_err}")
            continue

        if rel == SELF_PATH:
            continue

        full = os.path.join(repo_root, rel)
        if not os.path.isfile(full):
            continue

        try:
            with open(full, "rb") as fh:
                raw = fh.read()
        except OSError as exc:
            violations.append(f"{rel}: [io] could not read file: {exc}")
            continue

        # Skip binary files
        if b"\x00" in raw[:4096]:
            continue

        text = raw.decode("utf-8", errors="replace")
        for lineno, line in enumerate(text.splitlines(), 1):
            for rule_name, pattern, allow in CONTENT_RULES:
                for match in pattern.finditer(line):
                    matched = match.group(0)
                    if allow and allow.search(matched):
                        continue
                    # Redact potential secrets in output
                    display = "<redacted>" if rule_name in ("private-key", "credential-token") else matched
                    violations.append(f"{rel}:{lineno}: [{rule_name}] matched {display!r}")

    if violations:
        print(f"Repository hygiene check FAILED ({len(violations)} finding(s)):", file=sys.stderr)
        for v in violations:
            print(f"  {v}", file=sys.stderr)
        return 1

    scope = "staged" if args.staged else "tracked"
    print(f"Repository hygiene check passed ({len(files)} {scope} files scanned, 0 findings).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
