#!/usr/bin/env python3
"""Repo-wide Decree VII privacy, topology, and secret scanner.

Zero-dependency stdlib Python scanner enforcing:
- Zero personal first/last names or Court agent/host codenames (salted SHA-256 digests)
- Zero raw user-home directory paths
- Zero LAN/CGNAT/loopback/public IPv4 or IPv6 addresses (127.* loopback permitted
  ONLY in scripts/dom_smoke.mjs for the ephemeral local HTTP test server)
- Zero .local / .lan / .internal / .home.arpa domains
- Zero private keys, API keys, PATs, JWTs, Bearer tokens, or 1Password/Tailscale tokens
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import sys

SKIP_DIRS = {".git", "target", "__pycache__", "node_modules"}
SKIP_PREFIXES = ("bazel-",)

HOME_PATH_RE = re.compile(r"/(?:Users|home)/[A-Za-z0-9._-]+")
IPV4_RE = re.compile(
    r"(?<![\d.])(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)(?!(?:\.\d|\d))"
)
IPV6_RE = re.compile(r"\b[0-9a-fA-F]{1,4}(?::[0-9a-fA-F]{1,4}){4,7}\b")
IPV6_ULA_RE = re.compile(r"\b(?:fe80|fc[0-9a-f]{2}|fd[0-9a-f]{2})::[0-9a-fA-F:]*\b", re.IGNORECASE)
INTERNAL_TLD_RE = re.compile(r"\b[\w-]+\.(local|lan|internal|home\.arpa)(?=\b|\.)", re.IGNORECASE)

LOOPBACK_IPV4 = "127." + "0.0.1"
LOOPBACK_ALLOWLIST = {"scripts/dom_smoke.mjs"}

# Concatenated so this scanner never triggers its own secret regexes.
SECRET_PATTERNS: list[tuple[str, re.Pattern[str]]] = [
    ("private-key", re.compile(r"-----BEGIN [A-Z0-9 ]*PRIVATE " + r"KEY-----")),
    ("openai-key", re.compile(r"\bsk" + r"-[A-Za-z0-9]{20,}")),
    ("github-token", re.compile(r"\b(?:gh[pousr]_" + r"[A-Za-z0-9]{30,}|github_" + r"pat_[A-Za-z0-9_]{20,})")),
    ("slack-token", re.compile(r"\bxox[baprs]" + r"-[A-Za-z0-9-]{10,}")),
    ("aws-key", re.compile(r"\bAKIA" + r"[0-9A-Z]{16}\b")),
    ("google-key", re.compile(r"\bAIza" + r"[0-9A-Za-z_-]{35}\b")),
    ("jwt-token", re.compile(r"\beyJ[A-Za-z0-9_-]{10,}\." + r"[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}")),
    ("bearer-token", re.compile(r"(?i)\bBearer\s+" + r"(?!\[REDACTED:)[A-Za-z0-9._~+/=-]{16,}")),
    ("env-secret", re.compile(r"\b(?:TOKEN|SECRET|PASSWORD|API_" + r"KEY)\s*=\s*[\"']?[A-Za-z0-9_/+=-]{16,}")),
    ("1password-sa-token", re.compile(r"\bops_" + r"[A-Za-z0-9+/._-]{16,}")),
    ("1password-secret-key", re.compile(r"\bA3-" + r"[A-Z0-9]{6}-[A-Z0-9-]{11,}\b")),
    ("tailscale-key", re.compile(r"\btskey-" + r"(?:auth|api|client|oauth)-[A-Za-z0-9_-]{8,}\b")),
]

# Salted SHA-256 digests of banned owner/family/agent/host personal names (zero plaintext names).
DECREE_VII_SALT = "rattle-decree-vii-2026:"
DECREE_VII_DIGESTS = frozenset({
    "110c767384b36d4ab3c9ddd73fb75450615718a534bc6797b568447ccefd84dd",
    "1ae6429a27e4e37dc1bd7ff3229b187154a185372dc3c0c9acd03a5872e93a42",
    "39c04e90472d063387ce49b8c0f58f002e84d89110d22140ccd4470b2f97a943",
    "418b7fc5e085be1fcff2eef1e67b9bdb514f25c821016f2ad7d1897313a3ce19",
    "478b2db9124b10743313129c19821d4026f93f456db761b7e7c324404c102984",
    "4fab555b88a067f00c1a01d54b22a94b45c83d0b5b055d91ceda517fcc289442",
    "5961f0f6b000913795ac04c1aaa1457276721aa8ef52c6fe85f275f549a1bc05",
    "5ae6441b538fda1565e703694fe1c0ed3a0023b803a53c24be0810156f2d0a8a",
    "5ec9e45b626a516f908e5cd356fc0113986f9e1b19c91200406e9833a57fafa0",
    "62fbc9fd518c6db5db6d4d5725b2166e9782825a46a4d4dfc856d7d28704f814",
    "792bd97fa52fbab3055ed21947a974502aab7353bad7de3794a0604daff255f5",
    "7c405f2f55c6d3c3da2b34be1e400fcbc10964f65b608f6a5777ddcf2a5d127a",
    "8beacc706acee322061b5854e9d46c4cf61bcffe057cbfaf36477edb6bb33689",
    "9831f11502527ed469f17a49afa391137e0ad8d532c1573c90d83a0dd3af67c6",
    "9e545c6eb8613870c2912ce987479162eba87fda91c0203dba3eb0fa6fee4210",
    "b01ed6bdb602421776c8def4d05c068b814ef8ab6264ae29542378b7937d6754",
    "bb9e293d7cfd778fb16b59f7d2d55796f39307ef6d3871325e6b3e755d4679ad",
    "bd881455eb124cf7e9ea130ef01c49266d64c968b4407ff4915d61dc6bd9e7c7",
    "bfb0cca9774672d7e29e5e5d65aab27a191c99bc4ad43153ce687a8fcb96bf13",
    "c0ddb83d0cd03ca384b361877d549a412f08b3848afbc90cd59f6a4b6bb9ddb0",
    "e34778964a10ec54221497f0d3abc37760388826e98ea2da2d6bc5a4f04afa7c",
    "f18f9fb3a9d4cda7116b251bf6002e0a346f6b97cf8f2bec27a3c340c80e1086",
})

# Salted SHA-256 digests for exempt official brand phrase tokens (zero plaintext names).
BRAND_FIRST_DIGEST = "f18f9fb3a9d4cda7116b251bf6002e0a346f6b97cf8f2bec27a3c340c80e1086"
BRAND_POSSESSIVE_DIGEST = "cdbc9183db096cdff7ce76e9a53ffd566a8c0b0514d6f5275521db6706807226"
BRAND_SECOND_DIGEST = "31947f082e2b14991cc9223e298e329005e14cbabd90132d0f04ac92b0bc90b3"

TOKEN_RE = re.compile(r"[a-z0-9]+")


def _is_skipped(rel: Path) -> bool:
    for part in rel.parts:
        if part in SKIP_DIRS or any(part.startswith(p) for p in SKIP_PREFIXES):
            return True
    if rel.name == ".DS_Store":
        return True
    return False


def _is_text_file(path: Path) -> bool:
    try:
        chunk = path.read_bytes()[:4096]
    except OSError:
        return False
    return b"\x00" not in chunk


def _tok_digest(tok: str, digest_val_cache: dict[str, str]) -> str:
    dig = digest_val_cache.get(tok)
    if dig is None:
        dig = hashlib.sha256((DECREE_VII_SALT + tok).encode("utf-8")).hexdigest()
        digest_val_cache[tok] = dig
    return dig


def _check_salted_names(text: str, digest_val_cache: dict[str, str]) -> list[str]:
    tokens = TOKEN_RE.findall(text.lower())
    hits: list[str] = []
    seen: set[str] = set()
    n = len(tokens)
    for i, tok in enumerate(tokens):
        dig = _tok_digest(tok, digest_val_cache)
        if dig not in DECREE_VII_DIGESTS:
            continue
        if (
            dig == BRAND_FIRST_DIGEST
            and i + 2 < n
            and _tok_digest(tokens[i + 1], digest_val_cache) == BRAND_POSSESSIVE_DIGEST
            and _tok_digest(tokens[i + 2], digest_val_cache) == BRAND_SECOND_DIGEST
        ):
            continue
        if tok not in seen:
            seen.add(tok)
            hits.append("personal-or-court-name")
    return hits


def scan_file(path: Path, rel_posix: str, digest_val_cache: dict[str, str]) -> list[str]:
    findings: list[str] = []
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError as exc:
        return [f"{rel_posix}: failed to read ({exc})"]

    for line_no, line in enumerate(text.splitlines(), start=1):
        if HOME_PATH_RE.search(line):
            findings.append(f"{rel_posix}:{line_no}: raw home/user path leak")

        for m in IPV4_RE.finditer(line):
            ip = m.group(0)
            if ip == LOOPBACK_IPV4 and rel_posix in LOOPBACK_ALLOWLIST:
                continue
            findings.append(f"{rel_posix}:{line_no}: IPv4 address {ip}")

        if IPV6_RE.search(line) or IPV6_ULA_RE.search(line):
            findings.append(f"{rel_posix}:{line_no}: IPv6 address")

        for m in INTERNAL_TLD_RE.finditer(line):
            findings.append(f"{rel_posix}:{line_no}: internal domain {m.group(0)}")

        for sname, s_re in SECRET_PATTERNS:
            if s_re.search(line):
                findings.append(f"{rel_posix}:{line_no}: secret pattern ({sname})")

        if _check_salted_names(line, digest_val_cache):
            findings.append(f"{rel_posix}:{line_no}: Decree VII personal/court name leak")

    return findings


def scan_repo(root: Path) -> tuple[int, list[str]]:
    root = root.resolve()
    files_scanned = 0
    findings: list[str] = []
    digest_cache: dict[str, str] = {}

    if root.is_file():
        if _is_text_file(root):
            files_scanned = 1
            findings.extend(scan_file(root, root.name, digest_cache))
        return files_scanned, findings

    for path in sorted(root.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(root)
        if _is_skipped(rel):
            continue
        if not _is_text_file(path):
            continue
        files_scanned += 1
        findings.extend(scan_file(path, rel.as_posix(), digest_cache))

    return files_scanned, findings


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Repo-wide Decree VII privacy & secret scanner.")
    parser.add_argument("target", nargs="?", default=".", type=Path, help="Repository root or file to scan")
    parser.add_argument("--json", action="store_true", help="Emit JSON output")
    args = parser.parse_args(argv)

    if not args.target.exists():
        msg = f"target does not exist: {args.target}"
        if args.json:
            print(json.dumps({"status": "fail", "files_scanned": 0, "findings": [msg]}, indent=2))
        else:
            print(f"privacy_scan: FAIL ({msg})", file=sys.stderr)
        return 2

    files_scanned, findings = scan_repo(args.target)
    passed = len(findings) == 0
    if args.json:
        print(json.dumps({
            "status": "pass" if passed else "fail",
            "files_scanned": files_scanned,
            "finding_count": len(findings),
            "findings": findings,
        }, indent=2))
    else:
        print(f"privacy_scan: {'PASS' if passed else 'FAIL'} ({files_scanned} files, {len(findings)} findings)")
        for item in findings:
            print(f"  [LEAK] {item}")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
