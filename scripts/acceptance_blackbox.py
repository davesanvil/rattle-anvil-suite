#!/usr/bin/env python3
"""Independent black-box acceptance test suite for rattle_anvil_suite.

Verifies end-to-end acceptance criteria across all 5 compiled Rust library mirrors
(linked solely through their public `.rlib` interfaces in an ephemeral temp harness)
and the Porch Solar Mount web deliverables (`web/`).
"""

from __future__ import annotations

import io
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zipfile

REPO_ROOT = Path(__file__).resolve().parent.parent

RUST_BLACKBOX_HARNESS = r"""
use anvil_tolstack::{
    band_max_um, band_min_um, ceil_trig_um, floor_trig_um, has_clearance, lookup_trig_1e4,
    safety_factor_pass, worst_case_clearance_um, worst_case_stack_2x, Millideg, Newton,
    ToleranceBand, Um,
};
use datumlock_rt::{
    audit_manifold, eval_cylinder_bore_zone, eval_plane_zone, parse_binary_stl_header,
    parse_binary_stl_triangles, snap_coord_um, Axis, CylinderBoreSpec, PlaneZoneSpec, PointUm,
    StlError, TriangleUm,
};
use porch_mount_invariants::{
    check_load_retention, check_panel_mount_layout, check_panel_slot_hardware,
    check_r3_metal_first_config, check_rail_pad_stack, check_rail_post_anchor, check_tilt_step,
    ArchKind, PostCore, RailCore, AL_ANGLE_25X25X3P2_PCR_N, FLAT_BAR_3X25_PAIR_PCR_N,
    RS_M250B_CROSS_WIDTH_UM, RS_M250B_INNER_SPAN_UM, RS_M250B_OUTER_SPAN_UM,
    RS_M250B_SLOT_LEN_UM, RS_M250B_SLOT_WIDTH_UM, RS_M250B_SNOW_N, RS_M250B_UPLIFT_N,
};
use rattle_coldgate::{
    consume_approval, digest_eq, evaluate_mcp_airlock, evaluate_release_gate, evaluate_witnesses,
    ApprovalToken, CheckStatus, GateVerdict, McpDecision, McpMethod, ToolAnnotation,
    WitnessEntry, MAX_TOKEN_AGE_SECS, ZERO_DIGEST,
};
use rattle_gcode_guard::{
    check_move_um, check_profile_match, check_thermal_and_nozzle, validate_3mf_envelope,
    validate_gcode_stream, EnvelopeVerdict, ExtruderSlot, FilamentClass, PrinterProfile,
    StreamVerdict, ThermalVerdict, ThreeMfVerdict,
};
use std::fs;

fn make_binary_stl(tris: &[([f32; 3], [[f32; 3]; 3])]) -> Vec<u8> {
    let mut out = vec![0u8; 84 + 50 * tris.len()];
    out[..13].copy_from_slice(b"blackbox-test");
    out[80..84].copy_from_slice(&(tris.len() as u32).to_le_bytes());
    for (i, (n, verts)) in tris.iter().enumerate() {
        let base = 84 + 50 * i;
        for (j, c) in n.iter().enumerate() {
            out[base + 4 * j..base + 4 * j + 4].copy_from_slice(&c.to_le_bytes());
        }
        for (vi, v) in verts.iter().enumerate() {
            for (ci, c) in v.iter().enumerate() {
                let off = base + 12 + 12 * vi + 4 * ci;
                out[off..off + 4].copy_from_slice(&c.to_le_bytes());
            }
        }
    }
    out
}

fn closed_tetra_tris() -> Vec<([f32; 3], [[f32; 3]; 3])> {
    let a = [0.0f32, 0.0, 0.0];
    let b = [20.0f32, 0.0, 0.0];
    let c = [0.0f32, 20.0, 0.0];
    let d = [0.0f32, 0.0, 20.0];
    vec![
        ([0.0, 0.0, -1.0], [a, c, b]),
        ([0.0, -1.0, 0.0], [a, b, d]),
        ([-1.0, 0.0, 0.0], [a, d, c]),
        ([1.0, 1.0, 1.0], [b, c, d]),
    ]
}

fn test_anvil_tolstack() {
    assert!(Um::new(2_000_000).is_some());
    assert!(Um::new(2_000_001).is_none());
    assert!(Newton::new(100_000).is_some());
    assert!(Newton::new(100_001).is_none());
    assert!(Millideg::new(360_000).is_some());
    assert!(Millideg::new(360_001).is_none());

    let outer = ToleranceBand::new(50_000, 300, 300).unwrap();
    let inner = ToleranceBand::new(48_000, 200, 400).unwrap();
    assert_eq!(band_min_um(outer), 49_700);
    assert_eq!(band_max_um(inner), 48_400);
    assert_eq!(worst_case_clearance_um(49_700, 48_400), Some(1_300));
    assert!(has_clearance(outer, inner, 1_300));
    assert!(!has_clearance(outer, inner, 1_301));

    assert!(worst_case_stack_2x(44_450, 400, 1_500, 500, 49_250));
    assert!(!worst_case_stack_2x(44_450, 400, 1_500, 500, 49_249));

    assert!(safety_factor_pass(2_810, 5_620, 2, 1));
    assert!(!safety_factor_pass(2_810, 5_619, 2, 1));
    assert!(!safety_factor_pass(0, 5_620, 2, 1));
    assert!(!safety_factor_pass(2_810, 5_620, 0, 1));
    assert!(!safety_factor_pass(2_810, 5_620, 2, 0));

    let t45 = lookup_trig_1e4(45_000).expect("45 deg bracket");
    assert_eq!((t45.cos_lo, t45.cos_hi, t45.sin_lo, t45.sin_hi), (7_071, 7_072, 7_071, 7_072));
    assert!(lookup_trig_1e4(17_000).is_none());
    assert_eq!(ceil_trig_um(1_000, 7_072), 708);
    assert_eq!(floor_trig_um(1_000, 7_071), 707);
}

fn test_porch_mount_invariants() {
    assert_eq!(RS_M250B_UPLIFT_N, 2_810);
    assert_eq!(RS_M250B_SNOW_N, 6_320);
    assert_eq!(RS_M250B_INNER_SPAN_UM, 802_600);
    assert_eq!(RS_M250B_OUTER_SPAN_UM, 1_214_100);
    assert_eq!(RS_M250B_CROSS_WIDTH_UM, 729_000);
    assert_eq!(RS_M250B_SLOT_WIDTH_UM, 7_620);
    assert_eq!(RS_M250B_SLOT_LEN_UM, 10_160);

    // Rail pad stack
    assert!(check_rail_pad_stack(44_450, 400, 1_500, 50_000, 46_500, 500));
    assert!(!check_rail_pad_stack(44_450, 400, 1_500, 49_000, 46_500, 500));

    // >=2x uplift and >=2x buckling, zero plastic load
    assert!(check_load_retention(
        RS_M250B_UPLIFT_N,
        1_765,
        8_000,
        AL_ANGLE_25X25X3P2_PCR_N,
        8_000,
        0,
        true,
        true
    ));
    // Reject twin 3x25 flat bars (P_cr = 662 N)
    assert!(!check_load_retention(
        RS_M250B_UPLIFT_N,
        1_765,
        8_000,
        FLAT_BAR_3X25_PAIR_PCR_N,
        8_000,
        0,
        true,
        true
    ));
    // Reject any plastic load
    assert!(!check_load_retention(
        RS_M250B_UPLIFT_N,
        1_765,
        8_000,
        AL_ANGLE_25X25X3P2_PCR_N,
        8_000,
        1,
        true,
        true
    ));

    // RS-M250B slot & hardware: M6 fits 7.62 mm slot, M8 requires widening, >=18 mm fender + galvanic
    assert!(check_panel_slot_hardware(
        RS_M250B_SLOT_WIDTH_UM,
        RS_M250B_SLOT_LEN_UM,
        6_000,
        18_000,
        1_500,
        true
    ));
    assert!(!check_panel_slot_hardware(
        RS_M250B_SLOT_WIDTH_UM,
        RS_M250B_SLOT_LEN_UM,
        8_000,
        20_000,
        1_500,
        true
    ));
    assert!(check_panel_slot_hardware(8_500, RS_M250B_SLOT_LEN_UM, 8_000, 20_000, 1_500, true));
    assert!(!check_panel_slot_hardware(
        RS_M250B_SLOT_WIDTH_UM,
        RS_M250B_SLOT_LEN_UM,
        6_000,
        17_000,
        1_500,
        true
    ));
    assert!(!check_panel_slot_hardware(
        RS_M250B_SLOT_WIDTH_UM,
        RS_M250B_SLOT_LEN_UM,
        6_000,
        18_000,
        1_500,
        false
    ));

    // Layout inner vs outer pair
    assert!(check_panel_mount_layout(
        RS_M250B_INNER_SPAN_UM,
        RS_M250B_OUTER_SPAN_UM,
        1_130_000,
        false,
        RS_M250B_CROSS_WIDTH_UM,
        25_000,
        800_000,
        20_000
    ));
    assert!(!check_panel_mount_layout(
        RS_M250B_INNER_SPAN_UM,
        RS_M250B_OUTER_SPAN_UM,
        1_130_000,
        true,
        RS_M250B_CROSS_WIDTH_UM,
        25_000,
        800_000,
        20_000
    ));

    // Hollow vinyl rail rejection unless timber/steel post + metal tether
    assert!(!check_rail_post_anchor(
        ArchKind::MetalStirrup,
        RailCore::HollowVinyl,
        PostCore::HollowPvc,
        true
    ));
    assert!(!check_rail_post_anchor(
        ArchKind::MetalStirrup,
        RailCore::HollowVinyl,
        PostCore::TimberOrSteel,
        false
    ));
    assert!(check_rail_post_anchor(
        ArchKind::MetalStirrup,
        RailCore::HollowVinyl,
        PostCore::TimberOrSteel,
        true
    ));
    assert!(!check_rail_post_anchor(
        ArchKind::PlasticSaddle,
        RailCore::WoodRail,
        PostCore::TimberOrSteel,
        true
    ));

    // Tilt step (45 deg valid with 27.1 mm reach margin)
    let t45 = lookup_trig_1e4(45_000).unwrap();
    assert!(check_tilt_step(
        180_000,
        20_000,
        100_000,
        80_000,
        5_000,
        450_000,
        550_000,
        20_000,
        650_000,
        20_000,
        t45.cos_hi,
        t45.sin_hi,
        t45.sin_lo
    ));
    // Overflow / huge arm_half_h_um guard must fail closed cleanly
    assert!(!check_tilt_step(
        100,
        1u64 << 63,
        100_000,
        80_000,
        5_000,
        450_000,
        550_000,
        20_000,
        650_000,
        20_000,
        t45.cos_hi,
        t45.sin_hi,
        t45.sin_lo
    ));

    // R3 metal-first config: 0 deg stow tie, 0 plastic load parts, 1 flat 0.4 mm TPU pad
    assert!(check_r3_metal_first_config(AL_ANGLE_25X25X3P2_PCR_N, 1_765, true, 0, 1, 400));
    assert!(!check_r3_metal_first_config(AL_ANGLE_25X25X3P2_PCR_N, 1_765, false, 0, 1, 400));
    assert!(!check_r3_metal_first_config(AL_ANGLE_25X25X3P2_PCR_N, 1_765, true, 1, 1, 400));
    assert!(!check_r3_metal_first_config(AL_ANGLE_25X25X3P2_PCR_N, 1_765, true, 0, 2, 400));
    assert!(!check_r3_metal_first_config(AL_ANGLE_25X25X3P2_PCR_N, 1_765, true, 0, 1, 600));
}

fn test_datumlock_rt() {
    // Malformed / short / length mismatch / NaN STL rejection
    assert_eq!(parse_binary_stl_header(&[0u8; 83]), Err(StlError::TooShort));
    let mut bad_len = make_binary_stl(&closed_tetra_tris());
    bad_len.pop();
    assert_eq!(parse_binary_stl_header(&bad_len), Err(StlError::LengthMismatch));

    let mut nan_stl = make_binary_stl(&closed_tetra_tris());
    nan_stl[84 + 12..84 + 16].copy_from_slice(&f32::NAN.to_le_bytes());
    assert_eq!(parse_binary_stl_triangles(&nan_stl), Err(StlError::NonFiniteFloat));

    // Valid watertight tetrahedron
    let valid_stl = make_binary_stl(&closed_tetra_tris());
    let tris = parse_binary_stl_triangles(&valid_stl).expect("valid tetra STL");
    let rep = audit_manifold(&tris, 10).expect("manifold audit");
    assert!(rep.is_watertight);
    assert_eq!(rep.open_edges, 0);
    assert_eq!(rep.non_manifold_edges, 0);
    assert_eq!(rep.degenerate_triangles, 0);

    // Non-manifold / open mesh rejection
    let open_tris = &tris[..3];
    let open_rep = audit_manifold(open_tris, 10).expect("open mesh audit");
    assert!(!open_rep.is_watertight);
    assert!(open_rep.open_edges > 0);

    // Degenerate triangle rejection
    let degen = [TriangleUm {
        v0: PointUm { x: 0, y: 0, z: 0 },
        v1: PointUm { x: 100, y: 0, z: 0 },
        v2: PointUm { x: 200, y: 0, z: 0 },
    }];
    let degen_rep = audit_manifold(&degen, 10).expect("degenerate audit");
    assert!(!degen_rep.is_watertight);
    assert_eq!(degen_rep.degenerate_triangles, 1);

    // Weld snapping (Euclidean floor grid)
    assert_eq!(snap_coord_um(1_007, 10), 1_000);
    assert_eq!(snap_coord_um(-1, 10), -10);

    // Plane & cylinder bore squared-distance gates
    let plane_spec = PlaneZoneSpec {
        axis: Axis::Z,
        target_um: 0,
        capture_band_um: 500,
        max_drift_um: 100,
        min_vertices: 3,
    };
    let (p_ok, p_cnt, p_drift) = eval_plane_zone(&tris, plane_spec);
    assert!(p_ok && p_cnt == 3 && p_drift == 0);

    let bore_tris = [TriangleUm {
        v0: PointUm { x: 4_000, y: 0, z: 0 },
        v1: PointUm { x: 0, y: 4_000, z: 0 },
        v2: PointUm { x: -4_000, y: 0, z: 0 },
    }];
    let bore_spec = CylinderBoreSpec {
        axis: Axis::Z,
        c0_um: 0,
        c1_um: 0,
        nominal_dia_um: 8_000,
        radial_band_um: 200,
        max_radial_drift_um: 50,
        min_vertices: 3,
    };
    let (b_ok, b_cnt, b_dev) = eval_cylinder_bore_zone(&bore_tris, bore_spec);
    assert!(b_ok && b_cnt == 3 && b_dev == 0);

    // Underflow guard: radial_band_um > nominal_dia_um / 2 fails closed
    let bad_bore = CylinderBoreSpec {
        radial_band_um: 4_001,
        ..bore_spec
    };
    assert_eq!(eval_cylinder_bore_zone(&bore_tris, bad_bore), (false, 0, 0));
}

fn test_rattle_coldgate() {
    let expected = [0x11u8; 32];
    let other = [0x22u8; 32];
    let id1 = [0x01u8; 32];
    let id2 = [0x02u8; 32];
    let approver = [0xAAu8; 32];
    assert!(digest_eq(&expected, &expected));
    assert!(!digest_eq(&expected, &other));

    let w1 = WitnessEntry {
        check_id_hash: id1,
        tree_digest: expected,
        status: CheckStatus::Verified,
        firsthand: true,
        has_failed_before_on_digest: false,
    };
    let w2 = WitnessEntry { check_id_hash: id2, ..w1 };

    assert_eq!(evaluate_witnesses(&expected, 2, &[w1, w2]), GateVerdict::Allow);
    // Duplicate check ID rejection
    assert_eq!(evaluate_witnesses(&expected, 2, &[w1, w1]), GateVerdict::DenyDuplicateCheckId);
    // Digest mismatch rejection
    let stale = WitnessEntry { tree_digest: other, ..w2 };
    assert_eq!(evaluate_witnesses(&expected, 2, &[w1, stale]), GateVerdict::DenyStaleDigest);
    // Flake anti-laundering rejection
    let flaked = WitnessEntry { has_failed_before_on_digest: true, ..w2 };
    assert_eq!(evaluate_witnesses(&expected, 2, &[w1, flaked]), GateVerdict::DenyFlakeDetected);

    // Token age & monotonic consumption
    let tok = ApprovalToken {
        tree_digest: expected,
        approver_id_hash: approver,
        issued_at_s: 1_000,
        expires_at_s: 1_000 + MAX_TOKEN_AGE_SECS,
        consumed: false,
    };
    assert_eq!(
        evaluate_release_gate(&expected, 2, &[w1, w2], 1, 2, &[1, 3], 1, &tok, 2_000),
        GateVerdict::Allow
    );
    // Too-old token (> MAX_TOKEN_AGE_SECS)
    let old_tok = ApprovalToken {
        expires_at_s: 1_000 + MAX_TOKEN_AGE_SECS + 1,
        ..tok
    };
    assert_eq!(
        evaluate_release_gate(&expected, 2, &[w1, w2], 1, 2, &[1], 1, &old_tok, 2_000),
        GateVerdict::DenyApprovalMissingOrInvalid
    );
    // Zero approver rejected
    let zero_tok = ApprovalToken { approver_id_hash: ZERO_DIGEST, ..tok };
    assert_eq!(
        evaluate_release_gate(&expected, 2, &[w1, w2], 1, 2, &[1], 1, &zero_tok, 2_000),
        GateVerdict::DenyApprovalMissingOrInvalid
    );

    let (ok_consume, consumed_tok) = consume_approval(tok, &expected, 2_000);
    assert!(ok_consume && consumed_tok.consumed);
    let (ok_second, still_consumed) = consume_approval(consumed_tok, &expected, 2_001);
    assert!(!ok_second && still_consumed.consumed);

    // Fail-closed MCP airlock
    let ro_ok = ToolAnnotation {
        has_read_only_hint: true,
        read_only_hint: true,
        has_destructive_hint: true,
        destructive_hint: false,
    };
    assert_eq!(
        evaluate_mcp_airlock(false, McpMethod::ToolsCall, true, false, ro_ok),
        McpDecision::AllowReadOnlyTool
    );
    assert_eq!(
        evaluate_mcp_airlock(
            false,
            McpMethod::ToolsCall,
            true,
            false,
            ToolAnnotation { destructive_hint: true, ..ro_ok }
        ),
        McpDecision::DenyDestructiveHint
    );
    assert_eq!(
        evaluate_mcp_airlock(
            false,
            McpMethod::ToolsCall,
            true,
            false,
            ToolAnnotation { has_read_only_hint: false, ..ro_ok }
        ),
        McpDecision::DenyMissingReadOnlyHint
    );
}

fn test_rattle_gcode_guard(
    h2d_3mf_path: &str,
    h2c_valid_3mf_path: &str,
    trav_passwd_3mf_path: &str,
    trav_plate_3mf_path: &str,
) {
    assert!(!check_profile_match(PrinterProfile::H2D_04, PrinterProfile::H2C_04));
    assert!(check_profile_match(PrinterProfile::H2C_04, PrinterProfile::H2C_04));

    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::RightT0, 345_000, 100_000, 1_000),
        EnvelopeVerdict::VortekRackCollision
    );
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::LeftT1, 326_000, 100_000, 1_000),
        EnvelopeVerdict::VortekRackCollision
    );
    assert_eq!(
        check_thermal_and_nozzle(FilamentClass::ForbiddenAsaAbs, 400, 260, 100, false),
        ThermalVerdict::ForbiddenMaterial
    );
    assert_eq!(
        check_thermal_and_nozzle(FilamentClass::PetGf15, 200, 290, 95, true),
        ThermalVerdict::NozzleTooSmall
    );
    assert_eq!(
        check_thermal_and_nozzle(FilamentClass::PetGf15, 400, 290, 95, false),
        ThermalVerdict::NozzleTooSmall
    );
    assert_eq!(
        check_thermal_and_nozzle(FilamentClass::PetGf15, 400, 290, 95, true),
        ThermalVerdict::Ok
    );

    let h2d_gcode = b"G21\nG90\nT0\nM104 S230\nM140 S50\nG1 X345.0 Y150.0 Z0.4\n";
    assert_eq!(
        validate_gcode_stream(h2d_gcode, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        StreamVerdict::EnvelopeViolation(EnvelopeVerdict::VortekRackCollision)
    );
    for bad_stream in [
        b"G21\nT0\nG90 G1 X345\n".as_slice(),
        b"G21\nT0\nN10 G1 X345\n".as_slice(),
        b"G21\nT0\nG1X345.0Y100.0\n".as_slice(),
    ] {
        assert_eq!(
            validate_gcode_stream(bad_stream, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
            StreamVerdict::EnvelopeViolation(EnvelopeVerdict::VortekRackCollision)
        );
    }
    assert_eq!(
        validate_gcode_stream(
            b"N10 M109 S320\n",
            PrinterProfile::H2C_04,
            FilamentClass::Tpu95A,
            400,
            false
        ),
        StreamVerdict::ThermalViolation(ThermalVerdict::NozzleTempOutOfRange)
    );

    let h2d_3mf = fs::read(h2d_3mf_path).expect("read h2d 3mf");
    assert_eq!(
        validate_3mf_envelope(&h2d_3mf, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::ProfileMismatch
    );

    let h2c_valid_3mf = fs::read(h2c_valid_3mf_path).expect("read valid h2c 3mf");
    assert_eq!(
        validate_3mf_envelope(&h2c_valid_3mf, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::Ok
    );

    let trav_passwd_3mf = fs::read(trav_passwd_3mf_path).expect("read trav passwd 3mf");
    assert_eq!(
        validate_3mf_envelope(&trav_passwd_3mf, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::CorruptZip
    );

    let trav_plate_3mf = fs::read(trav_plate_3mf_path).expect("read trav plate 3mf");
    assert_eq!(
        validate_3mf_envelope(&trav_plate_3mf, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::CorruptZip
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert!(args.len() == 5, "expected 4 fixture paths");
    test_anvil_tolstack();
    test_porch_mount_invariants();
    test_datumlock_rt();
    test_rattle_coldgate();
    test_rattle_gcode_guard(&args[1], &args[2], &args[3], &args[4]);
    println!("BLACKBOX_RUST_ACCEPTANCE: PASS");
}
"""


def build_stored_3mf(entries: dict[str, bytes]) -> bytes:
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, mode="w", compression=zipfile.ZIP_STORED) as zf:
        for name, data in entries.items():
            zi = zipfile.ZipInfo(name)
            zi.compress_type = zipfile.ZIP_STORED
            zf.writestr(zi, data)
    return buf.getvalue()


def run_rust_blackbox() -> None:
    build = subprocess.run(
        ["cargo", "build", "--workspace"],
        cwd=str(REPO_ROOT),
        text=True,
        capture_output=True,
        check=False,
    )
    if build.returncode != 0:
        raise RuntimeError(f"cargo build --workspace failed:\n{build.stderr}")

    debug_dir = REPO_ROOT / "target" / "debug"
    rlibs = {
        "anvil_tolstack": debug_dir / "libanvil_tolstack.rlib",
        "porch_mount_invariants": debug_dir / "libporch_mount_invariants.rlib",
        "datumlock_rt": debug_dir / "libdatumlock_rt.rlib",
        "rattle_coldgate": debug_dir / "librattle_coldgate.rlib",
        "rattle_gcode_guard": debug_dir / "librattle_gcode_guard.rlib",
    }
    for name, p in rlibs.items():
        if not p.is_file():
            raise RuntimeError(f"missing compiled rlib for {name}: {p}")

    h2d_3mf = build_stored_3mf({
        "Metadata/project_settings.config": b"printer_model = H2D\nprintable_area = 350x320\nnozzle_diameter = 0.4\n",
        "Metadata/plate_1.gcode": b"G21\nG90\nT0\nM104 S230\nM140 S50\nG1 X345.0 Y150.0 Z0.4\n",
    })
    h2c_valid_3mf = build_stored_3mf({
        "Metadata/project_settings.config": b"printer_model = H2C\nprintable_area = 330x320\nnozzle_diameter = 0.4\n",
        "Metadata/plate_1.gcode": b"G21\nG90\nT0\nM104 S230\nM140 S50\nG1 X120.0 Y160.0 Z0.4\n",
    })
    trav_passwd_3mf = build_stored_3mf({
        "Metadata/project_settings.config": b"printer_model = H2C\nprintable_area = 330x320\nnozzle_diameter = 0.4\n",
        "Metadata/plate_1.gcode": b"G21\nG90\nT0\nM104 S230\nM140 S50\nG1 X120.0 Y160.0 Z0.4\n",
        "../../../etc/passwd": b"evil",
    })
    trav_plate_3mf = build_stored_3mf({
        "Metadata/project_settings.config": b"printer_model = H2C\nprintable_area = 330x320\nnozzle_diameter = 0.4\n",
        "Metadata/plate_../../evil.gcode": b"G21\nG90\nT0\nM104 S230\nM140 S50\nG1 X120.0 Y160.0 Z0.4\n",
    })

    with tempfile.TemporaryDirectory(prefix="rattle_blackbox_") as tmp:
        tmp_path = Path(tmp)
        rs_path = tmp_path / "blackbox.rs"
        bin_path = tmp_path / "blackbox_bin"
        h2d_path = tmp_path / "h2d_bad.3mf"
        h2c_path = tmp_path / "h2c_pad.3mf"
        trav1_path = tmp_path / "trav_passwd.3mf"
        trav2_path = tmp_path / "trav_plate.3mf"
        rs_path.write_text(RUST_BLACKBOX_HARNESS, encoding="utf-8")
        h2d_path.write_bytes(h2d_3mf)
        h2c_path.write_bytes(h2c_valid_3mf)
        trav1_path.write_bytes(trav_passwd_3mf)
        trav2_path.write_bytes(trav_plate_3mf)

        cmd = [
            "rustc",
            "--edition",
            "2021",
            str(rs_path),
            "-L",
            str(debug_dir / "deps"),
            "-o",
            str(bin_path),
        ]
        for crate_name, rlib_path in rlibs.items():
            cmd.extend(["--extern", f"{crate_name}={rlib_path}"])

        comp = subprocess.run(cmd, text=True, capture_output=True, check=False)
        if comp.returncode != 0:
            raise RuntimeError(f"rustc blackbox compilation failed:\n{comp.stderr}")

        exe = subprocess.run(
            [str(bin_path), str(h2d_path), str(h2c_path), str(trav1_path), str(trav2_path)],
            text=True,
            capture_output=True,
            check=False,
        )
        if exe.returncode != 0 or "BLACKBOX_RUST_ACCEPTANCE: PASS" not in exe.stdout:
            raise RuntimeError(
                f"blackbox binary failed (rc={exe.returncode}):\n{exe.stdout}\n{exe.stderr}"
            )


def verify_web_deliverables() -> None:
    index_html = (REPO_ROOT / "web" / "index.html").read_text(encoding="utf-8")
    vis_html = (REPO_ROOT / "web" / "porch-load-visualizer.html").read_text(encoding="utf-8")
    vis_js = (REPO_ROOT / "web" / "assets" / "visualizer.js").read_text(encoding="utf-8")
    guide_html = (REPO_ROOT / "web" / "porch-mount-pocket-guide.html").read_text(encoding="utf-8")
    guide_js = (REPO_ROOT / "web" / "assets" / "pocket-guide.js").read_text(encoding="utf-8")

    combined = "\n".join([index_html, vis_html, vis_js, guide_html, guide_js])
    required_phrases = [
        ("RS-M250B", combined),
        ("2.81 kN", combined),
        ("6.32 kN", combined),
        ("site wind load", index_html.lower()),
        ("site wind load", vis_html.lower()),
        ("site wind load", guide_html.lower()),
        ("qualified site check", combined.lower()),
        ("0.4 mm", guide_html),
        ("37,000 N", vis_js),
        ("check_rail_pad_stack", guide_js),
        ("check_load_retention", guide_js),
        ("check_r3_metal_first_config", guide_js),
    ]
    for needle, haystack in required_phrases:
        if needle not in haystack:
            raise RuntimeError(f"web deliverable missing required engineering disclosure: {needle!r}")

    # Verify integer RS-M250B constants in pocket-guide.js match porch_mount_invariants
    for const_lit in ("802600", "1214100", "729000", "7620", "10160", "37000"):
        if const_lit not in guide_js:
            raise RuntimeError(f"web/assets/pocket-guide.js missing Rattle parity constant {const_lit}")


def main() -> int:
    run_rust_blackbox()
    verify_web_deliverables()
    print(json.dumps({
        "status": "pass",
        "rust_blackbox_crates": 5,
        "web_engineering_checks": "pass",
    }))
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as exc:
        print(f"acceptance_blackbox: FAIL ({exc})", file=sys.stderr)
        sys.exit(1)
