# `rattle_anvil_suite`

Ponytail KF6 verified Rattle void libraries and Porch Solar Mount (`RS-M250B`) engineering suite.

## Architecture & Dual Verification

Because `anthropics/rattle` (`rattlec` / Bazel) targets `x86_64-linux` + AVX2, this repository pairs pure formal Rattle crates (`crates/*`) with 1:1 executable Rust verification mirrors (`rust/*`), Chronicle-compliant interactive engineering tools (`web/*`), and automated verification gates (`scripts/*`):

| Crate | Rattle Source (`#![total]`, 0 axioms) | Rust Mirror & Tests | Scope |
|---|---|---|---|
| `anvil-tolstack` | `crates/anvil-tolstack` (`anvil_tolstack`) | `rust/anvil-tolstack` | Integer SI units (`um`, `N`, `mdeg`), tolerance bands, 2x stackup, rational safety factor, `1e4` interval trig |
| `porch_mount_invariants` | `crates/porch_mount_invariants` (`porch_mount_invariants`) | `rust/porch_mount_invariants` | Porch mount invariants dogfooding `anvil-tolstack`: stackup, `2x` uplift/buckling, tilt steps, `RS-M250B` slots/layout, post anchors, r3 metal-first gate |
| `datumlock-rt` | `crates/datumlock-rt` (`datumlock_rt`) | `rust/datumlock-rt` | Pure-integer binary STL metrology (`84 + 50*n`), `O(E log E)` half-edge manifold audit, plane & cylindrical bore squared-distance gates |
| `rattle-coldgate` | `crates/rattle-coldgate` (`rattle_coldgate`) | `rust/rattle-coldgate` | Zero-heap `[u8; 32]` witness verification, cross-family review & digest-bound approval kernel, fail-closed MCP airlock |
| `rattle-gcode-guard` | `crates/rattle-gcode-guard` (`rattle_gcode_guard`) | `rust/rattle-gcode-guard` | H2C Vortek (`330 x 320 mm`) vs H2D (`350 x 320 mm`) envelope & keepout guard, thermal/nozzle checks, modal G-code & `.3mf` validator |

## Porch Solar Mount Worst-Case Load Assumptions & Site Notice

- **Panel Ground Truth (`RS-M250B`):** `1540 x 760 x 30 mm`, `12.2 kg` (`1.1704 m^2`), `14 x (7.62 x 10.16 mm)` mounting slots, `802.6 mm` inner / `1214.1 mm` outer / `729.0 mm` cross-width spacing.
- **Worst-Case Design Loads:** `2.81 kN` (`2400 Pa`) certified uplift, `6.32 kN` (`5400 Pa`) snow/downforce, `1,765 N/frame` max tilt wind downforce, and a mandatory `>= 2x` safety floor on primary metal load paths, independent post tethers, and strut Euler buckling (`25 x 25 x 3.2 mm` aluminum angle `P_cr = 37 kN` vs rejected twin `3 x 25 mm` flat bars `662 N/pair`).
- **Metal-First Rule & Print Scope:** `0` structural plastic load-bearing parts (`plastic_load_n == 0`), `M6`/`M8` stainless fasteners with `>= 18-20 mm` OD (`>= 1.5 mm`) fender washers + galvanic isolating washers, positive `0 deg` bolted stow tie, and only `1` flat non-marring `0.4 mm` TPU bumper pad.
- **Site Check Disclosure:** These worst-case assumptions verify the mount and panel hardware envelopes only; **actual site wind load, rail/post attachment continuity, and deck framing capacity still require a qualified site check before permanent installation.**

## Verification

### Machine-Checked Offline `x86_64-linux` Rattle Proofs (5 / 5 PASS, 0 Axioms)

All five crates (`crates/` git tree `22ddcee9c534f350ef2e9d924e5065beed5bac5f`) compiled and discharged every proof obligation under offline `--network=none` Bazel `9.3.1` on an `x86_64-linux` + AVX2 proof host against pinned `anthropics/rattle` commit `3237c1496bb7566637d2bacf51c67d8c984d4e56` (`rules_rust 0.74.0`, Rust `nightly/2026-08-15`, compiler SHA-256 `f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0` unchanged before and after; `0` `*.axioms` files across the output base):

| Bazel Target | `bazel build` | Cold Proof | `warden surface` | `.theorem` SHA-256 (prefix) |
|---|---|---:|---|---|
| `//crates/anvil-tolstack:anvil_tolstack` | **PASS (`rc=0`)** | 7.25 s | `0` red, `0` unread, `0` axioms | `ac7e6e8df17e` |
| `//crates/porch_mount_invariants:porch_mount_invariants` | **PASS (`rc=0`)** | <19.9 s | `0` red, `0` unread, `0` axioms | `16f7c8c2bc56` |
| `//crates/datumlock-rt:datumlock_rt` | **PASS (`rc=0`)** | 9.69 s | `0` red, `0` unread, `0` axioms | `ca72d27db758` |
| `//crates/rattle-coldgate:rattle_coldgate` | **PASS (`rc=0`)** | 5.73 s | `0` red, `0` unread, `0` axioms | `98d96781924c` |
| `//crates/rattle-gcode-guard:rattle_gcode_guard` | **PASS (`rc=0`)** | 8.99 s | `0` red, `0` unread, `0` axioms | `ba31083329c4` |

> **Reproducibility & `warden verdict` note:** Because upstream `anthropics/rattle` is not yet published on the Bazel Central Registry (BCR), the committed `MODULE.bazel` declares `bazel_dep(name = "rattle", version = "")` without a host-specific path. To reproduce the `bazel build` proofs locally on `x86_64-linux` + AVX2, overlay a `local_path_override(module_name = "rattle", path = "<path-to-rattle-checkout>/rattle")` plus Rattle's pinned `rules_rust 0.74.0` / `nightly/2026-08-15` toolchain block and lockfile from `anthropics/rattle` @ `3237c1496bb7566637d2bacf51c67d8c984d4e56` (matching the overlaid proof-host workspace used above). Running `warden verdict --json -- bazel build //crates/<pkg>:<name>` on that overlaid workspace returned `exit_code: 0`, `axioms: []`, `unproved: []`, and `0` `BAZELRC_RED` flags for all five crates; `rattle-warden` conservatively assigns `no-verdict` whenever `local_path_override` overrides `@rattle` until BCR hosting removes local overrides.

### Local / CI Checks (Portable Across macOS ARM64 & Linux)

- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo test --workspace --locked` (executable 1:1 Rust parity + edge-case suites)
- `python3 -B scripts/acceptance_blackbox.py` (black-box public `.rlib` + web checks)
- `python3 -B -m warden surface --json crates/<pkg>` (`0` red, `0` unread, `0` axioms)
- `python3 -B scripts/privacy_scan.py .` (`0` leaks)
- `node scripts/dom_smoke.mjs` (3 Chronicle pages × 3 viewports, `0` console/CSP/layout errors)
- `python3 -B scripts/verify_all.py` (unified local runner; runs optional brand checker when installed)

## License

[Apache-2.0](LICENSE). Independent project by Dave's Anvil, not made or endorsed by Anthropic.
