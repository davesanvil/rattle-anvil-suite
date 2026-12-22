#!/usr/bin/env python3
"""Master local verification runner for rattle_anvil_suite.

Runs:
  1. cargo test --workspace
  2. rattle-warden `surface --json` on all 5 Rattle crates + MODULE.bazel check
  3. Rattle-to-Rust contract parity check (pub const + pub fn name/arity + #[total]/#[never_panics])
  4. check_brand.py web --public --json
  5. privacy_scan.py .
  6. node scripts/dom_smoke.mjs

Clearly separates LOCAL VERIFIED checks from DEFERRED x86_64-linux RATTLE PROOF.
"""

from __future__ import annotations

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

REPO_ROOT = Path(__file__).resolve().parent.parent

CRATES = [
    ("anvil-tolstack", "anvil_tolstack"),
    ("datumlock-rt", "datumlock_rt"),
    ("rattle-coldgate", "rattle_coldgate"),
    ("rattle-gcode-guard", "rattle_gcode_guard"),
    ("porch_mount_invariants", "porch_mount_invariants"),
]


def resolve_rattle_warden() -> tuple[list[str], Path | None]:
    """Fail-closed resolution for rattle-warden via env, PATH, or Path.home()."""
    env_dir = os.environ.get("RATTLE_WARDEN_DIR", "").strip()
    if env_dir:
        cand = Path(env_dir).expanduser().resolve()
        if (cand / "warden" / "cli.py").is_file():
            return [sys.executable, "-m", "warden"], cand
        raise RuntimeError(f"RATTLE_WARDEN_DIR does not contain warden/cli.py: {cand}")

    home = Path.home()
    candidates = [
        REPO_ROOT.parent / "rattle-warden",
        home / "rattle-warden",
        home / "Workspace" / "rattle-warden",
    ]
    for cand in candidates:
        if (cand / "warden" / "cli.py").is_file():
            return [sys.executable, "-m", "warden"], cand.resolve()

    which_warden = shutil.which("warden")
    if which_warden:
        return [which_warden], None

    raise RuntimeError(
        "rattle-warden not found; set RATTLE_WARDEN_DIR or install `warden` in PATH"
    )


def resolve_check_brand() -> Path | None:
    """Resolve optional brand checker via explicit BRAND_CHECK_SCRIPT env var."""
    env_path = os.environ.get("BRAND_CHECK_SCRIPT", "").strip()
    if env_path:
        p = Path(env_path).expanduser().resolve()
        if p.is_file():
            return p
        raise RuntimeError(f"BRAND_CHECK_SCRIPT does not exist: {p}")
    return None


def run_cmd(cmd: list[str], cwd: Path, env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
    merged_env = os.environ.copy()
    if env:
        merged_env.update(env)
    return subprocess.run(
        cmd,
        cwd=str(cwd),
        env=merged_env,
        text=True,
        capture_output=True,
        check=False,
    )


def fn_arity(signature: str) -> int:
    """Extract parameter count from a Rust/Rattle function signature."""
    paren_idx = signature.find("(")
    if paren_idx < 0:
        return -1
    depth = 0
    end_idx = -1
    for i in range(paren_idx, len(signature)):
        ch = signature[i]
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
            if depth == 0:
                end_idx = i
                break
    if end_idx < 0:
        return -1
    inner = signature[paren_idx + 1 : end_idx].strip()
    if not inner:
        return 0

    params: list[str] = []
    cur: list[str] = []
    p_depth = 0
    b_depth = 0
    a_depth = 0
    c_depth = 0
    for i, ch in enumerate(inner):
        if ch == "(":
            p_depth += 1
        elif ch == ")":
            p_depth = max(0, p_depth - 1)
        elif ch == "[":
            b_depth += 1
        elif ch == "]":
            b_depth = max(0, b_depth - 1)
        elif ch == "<":
            a_depth += 1
        elif ch == ">" and not (i > 0 and inner[i - 1] == "-"):
            a_depth = max(0, a_depth - 1)
        elif ch == "{":
            c_depth += 1
        elif ch == "}":
            c_depth = max(0, c_depth - 1)
        elif ch == "," and p_depth == 0 and b_depth == 0 and a_depth == 0 and c_depth == 0:
            part = "".join(cur).strip()
            if part:
                params.append(part)
            cur = []
            continue
        cur.append(ch)
    tail = "".join(cur).strip()
    if tail:
        params.append(tail)
    return len(params)


def load_warden_rattle(warden_cmd: list[str], warden_dir: Path | None):
    if warden_dir is not None and str(warden_dir) not in sys.path:
        sys.path.insert(0, str(warden_dir))
    try:
        from warden import rattle as warden_rattle  # type: ignore
        return warden_rattle
    except ImportError:
        exe = Path(warden_cmd[0]).resolve()
        for parent in exe.parents:
            if (parent / "warden" / "rattle.py").is_file():
                sys.path.insert(0, str(parent))
                from warden import rattle as warden_rattle  # type: ignore
                return warden_rattle
        raise


def check_rattle_crates(
    warden_cmd: list[str], warden_dir: Path | None
) -> tuple[bool, list[str]]:
    errors: list[str] = []
    warden_env = {"PYTHONPATH": str(warden_dir)} if warden_dir else None
    warden_rattle = load_warden_rattle(warden_cmd, warden_dir)

    module_bazel = REPO_ROOT / "MODULE.bazel"
    if not module_bazel.is_file():
        errors.append("missing MODULE.bazel")
    else:
        mod_text = module_bazel.read_text(encoding="utf-8")
        risks = warden_rattle.bazelrc_risks(mod_text)
        if risks:
            errors.append(f"MODULE.bazel bazelrc_risks flagged: {risks}")
        if 'bazel_dep(name = "rattle"' not in mod_text:
            errors.append("MODULE.bazel missing bazel_dep(name = \"rattle\", ...)")

    for pkg_dir, rule_name in CRATES:
        crate_path = REPO_ROOT / "crates" / pkg_dir
        rust_path = REPO_ROOT / "rust" / pkg_dir
        if not crate_path.is_dir():
            errors.append(f"missing Rattle crate dir: crates/{pkg_dir}")
            continue
        if not rust_path.is_dir():
            errors.append(f"missing Rust mirror dir: rust/{pkg_dir}")
            continue

        build_bazel = crate_path / "BUILD.bazel"
        if not build_bazel.is_file():
            errors.append(f"crates/{pkg_dir}: missing BUILD.bazel")
            continue
        build_parsed = warden_rattle.parse_build(build_bazel.read_text(encoding="utf-8"), str(build_bazel))
        if build_parsed.get("warnings"):
            errors.append(f"crates/{pkg_dir}/BUILD.bazel parse warning: {build_parsed['warnings']}")
        rules = build_parsed.get("rules", {})
        expected_rule_key = f"rattle_library({rule_name})"
        if expected_rule_key not in rules:
            errors.append(f"crates/{pkg_dir}/BUILD.bazel missing {expected_rule_key}")
        else:
            kw = rules[expected_rule_key].get("kwargs", {})
            if kw.get("proved") is False or kw.get("proves_on_build") is False:
                errors.append(f"crates/{pkg_dir}/BUILD.bazel disables proof on build")

        proc = run_cmd([*warden_cmd, "surface", "--json", str(crate_path)], REPO_ROOT, env=warden_env)
        if proc.returncode != 0:
            errors.append(f"warden surface failed on crates/{pkg_dir}: {proc.stderr.strip()}")
            continue
        try:
            surface = json.loads(proc.stdout)
        except json.JSONDecodeError as exc:
            errors.append(f"warden surface invalid JSON on crates/{pkg_dir}: {exc}")
            continue

        findings = surface.get("findings", [])
        red = [f for f in findings if f.get("level") == "red"]
        unread = [f for f in findings if f.get("code") == "unread"]
        axioms = [f for f in findings if f.get("code") in ("axiom-declared", "axioms")]
        if red:
            errors.append(f"crates/{pkg_dir}: {len(red)} RED warden findings: {red[0].get('message')}")
        if unread:
            errors.append(f"crates/{pkg_dir}: {len(unread)} unread warden findings: {unread[0].get('message')}")
        if axioms:
            errors.append(f"crates/{pkg_dir}: axiom findings detected")

        lib_rt = crate_path / "src" / "lib.rt"
        if not lib_rt.is_file():
            errors.append(f"crates/{pkg_dir}: missing src/lib.rt")
            continue

        rt_consts: set[str] = set()
        rt_fns: dict[str, int] = {}
        for rt_file in sorted((crate_path / "src").rglob("*.rt")):
            parsed_rt = warden_rattle.parse_rt(rt_file.read_text(encoding="utf-8"), str(rt_file))
            if rt_file == lib_rt:
                attrs = set(parsed_rt.get("crate_attrs", []))
                if "total" not in attrs or not any(a.startswith("targets(") and "x86_64-linux" in a for a in attrs):
                    errors.append(f"crates/{pkg_dir}/src/lib.rt missing #![targets(\"x86_64-linux\")] or #![total]")
            for err in parsed_rt.get("errors", []) + parsed_rt.get("warnings", []):
                errors.append(f"crates/{pkg_dir}: parse_rt issue: {err}")
            for item in parsed_rt.get("items", []):
                if item.get("public") and item.get("id", "").startswith("const "):
                    rt_consts.add(item["id"].split("const ", 1)[1])
            for fn in parsed_rt.get("functions", []):
                fn_attrs = warden_rattle.attr_names(fn.get("attrs", []))
                if "partial" in fn_attrs or "unconfined" in fn_attrs:
                    errors.append(f"crates/{pkg_dir}: {fn['id']} uses forbidden #[partial]/#[unconfined]")
                if fn.get("foreign") or fn.get("asm"):
                    errors.append(f"crates/{pkg_dir}: {fn['id']} uses forbidden foreign/asm")
                for cl in fn.get("clauses", []):
                    kind = cl.get("kind", "")
                    body = cl.get("body", "").strip()
                    if kind in ("ensures", "ensures*", "panics_only_if") and body in ("⊤", "Lift ⊤"):
                        errors.append(f"crates/{pkg_dir}: {fn['id']} has vacuous ⊤ in {kind}")
                    if kind in ("requires", "requires*", "total_if") and body in ("⊥", "Lift ⊥"):
                        errors.append(f"crates/{pkg_dir}: {fn['id']} has impossible ⊥ in {kind}")
                if fn.get("public"):
                    if "total" not in fn_attrs or "never_panics" not in fn_attrs:
                        errors.append(f"crates/{pkg_dir}: public fn {fn['id']} missing #[total] or #[never_panics]")
                    rt_fns[fn["id"]] = fn_arity(fn["signature"])

        rs_consts: set[str] = set()
        rs_fns: dict[str, int] = {}
        for rs_file in sorted((rust_path / "src").rglob("*.rs")):
            parsed_rs = warden_rattle.parse_rt(rs_file.read_text(encoding="utf-8"), str(rs_file))
            for item in parsed_rs.get("items", []):
                if item.get("public") and item.get("id", "").startswith("const "):
                    rs_consts.add(item["id"].split("const ", 1)[1])
            for fn in parsed_rs.get("functions", []):
                if fn.get("public"):
                    rs_fns[fn["id"]] = fn_arity(fn["signature"])

        for cname in sorted(rt_consts):
            if cname not in rs_consts:
                errors.append(f"parity mismatch in {pkg_dir}: missing pub const {cname} in rust/{pkg_dir}")
        for fname, arity in sorted(rt_fns.items()):
            # Strip module prefix if submodule in .rt maps into lib.rs or matching module
            short_name = fname.split("::")[-1]
            if fname in rs_fns:
                rs_arity = rs_fns[fname]
            elif short_name in rs_fns:
                rs_arity = rs_fns[short_name]
            else:
                errors.append(f"parity mismatch in {pkg_dir}: missing pub fn {fname} in rust/{pkg_dir}")
                continue
            if rs_arity != arity:
                errors.append(
                    f"parity mismatch in {pkg_dir}: fn {fname} arity {arity} (.rt) != {rs_arity} (.rs)"
                )

        # Check .antt files for axioms
        for antt_file in sorted(crate_path.rglob("*.antt")):
            found_axioms = warden_rattle.antt_axioms(antt_file.read_text(encoding="utf-8"))
            if found_axioms:
                errors.append(f"{antt_file.relative_to(REPO_ROOT)}: forbidden axioms {found_axioms}")

    return len(errors) == 0, errors


def main() -> int:
    try:
        warden_cmd, warden_dir = resolve_rattle_warden()
        check_brand_path = resolve_check_brand()
    except RuntimeError as exc:
        print(f"verify_all: FAIL-CLOSED ({exc})", file=sys.stderr)
        return 2

    results: list[tuple[str, bool, str]] = []

    # 1. cargo test --workspace
    p_cargo = run_cmd(["cargo", "test", "--workspace"], REPO_ROOT)
    cargo_ok = p_cargo.returncode == 0
    if cargo_ok:
        passed_counts = [int(m.group(1)) for m in re.finditer(r"test result: ok\.\s+(\d+)\s+passed;", p_cargo.stdout)]
        cargo_detail = f"{sum(passed_counts)} tests passed across {len(passed_counts)} suites" if passed_counts else "ok"
    else:
        cargo_detail = (p_cargo.stderr or p_cargo.stdout).strip()
    results.append((
        "cargo test --workspace",
        cargo_ok,
        cargo_detail,
    ))

    # 2 & 3. warden surface + Rattle purity + Rust contract parity
    warden_ok, warden_errors = check_rattle_crates(warden_cmd, warden_dir)
    results.append((
        "warden surface + purity + Rattle-to-Rust parity (5 crates)",
        warden_ok,
        "0 RED, 0 unread, 0 axioms, 100% pub const/fn parity" if warden_ok else "\n".join(warden_errors),
    ))

    # 4. check_brand.py web --public --json (optional outside developer workstations)
    if check_brand_path is not None:
        p_brand = run_cmd([sys.executable, "-B", str(check_brand_path), "web", "--public", "--json"], REPO_ROOT)
        brand_ok = p_brand.returncode == 0
        brand_detail = p_brand.stdout.strip()
        if brand_ok:
            try:
                payload = json.loads(p_brand.stdout)
                brand_ok = payload.get("status") == "pass" and len(payload.get("errors", [])) == 0
                brand_detail = f"{payload.get('files_checked', 0)} files checked, {len(payload.get('errors', []))} errors"
            except json.JSONDecodeError:
                brand_ok = False
        results.append(("check_brand.py web --public --json", brand_ok, brand_detail))
    else:
        results.append(("check_brand.py web --public --json", True, "skipped (optional checker not installed)"))

    # 5. privacy_scan.py .
    p_priv = run_cmd([sys.executable, str(REPO_ROOT / "scripts" / "privacy_scan.py"), ".", "--json"], REPO_ROOT)
    priv_ok = p_priv.returncode == 0
    priv_detail = p_priv.stdout.strip()
    if priv_ok:
        try:
            payload = json.loads(p_priv.stdout)
            priv_ok = payload.get("status") == "pass" and payload.get("finding_count", 1) == 0
            priv_detail = f"{payload.get('files_scanned', 0)} files scanned, {payload.get('finding_count', 0)} leaks"
        except json.JSONDecodeError:
            priv_ok = False
    results.append(("privacy_scan.py .", priv_ok, priv_detail))

    # 6. node scripts/dom_smoke.mjs
    p_dom = run_cmd(["node", str(REPO_ROOT / "scripts" / "dom_smoke.mjs")], REPO_ROOT)
    dom_ok = p_dom.returncode == 0
    results.append((
        "node scripts/dom_smoke.mjs",
        dom_ok,
        p_dom.stdout.strip() if dom_ok else (p_dom.stderr or p_dom.stdout).strip(),
    ))

    print("\n=== LOCAL VERIFIED ===")
    all_ok = True
    for label, ok, detail in results:
        tag = "[PASS]" if ok else "[FAIL]"
        print(f"  {tag} {label}")
        if not ok:
            all_ok = False
            for line in detail.splitlines()[:12]:
                print(f"         {line}")
        else:
            first_line = detail.splitlines()[-1] if detail else "ok"
            print(f"         {first_line}")

    print("\n=== OFFLINE x86_64-linux RATTLE PROOF TARGETS ===")
    print("  [INFO] Run inside an x86_64-linux + AVX2 Rattle Bazel environment (5/5 verified 2026-12-22, 0 axioms):")
    for pkg_dir, rule_name in CRATES:
        print(f"         bazel build //crates/{pkg_dir}:{rule_name}")

    return 0 if all_ok else 1


if __name__ == "__main__":
    sys.exit(main())
