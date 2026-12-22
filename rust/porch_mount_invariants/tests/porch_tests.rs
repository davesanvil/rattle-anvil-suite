use anvil_tolstack::lookup_trig_1e4;
use porch_mount_invariants::{
    check_load_retention, check_panel_mount_layout, check_panel_slot_hardware,
    check_r3_metal_first_config, check_rail_pad_stack, check_rail_post_anchor, check_tilt_step,
    ArchKind, PostCore, RailCore, AL_ANGLE_25X25X3P2_PCR_N, FLAT_BAR_3X25_PAIR_PCR_N,
    RS_M250B_CROSS_WIDTH_UM, RS_M250B_INNER_SPAN_UM, RS_M250B_LEN_UM, RS_M250B_OUTER_SPAN_UM,
    RS_M250B_SLOT_LEN_UM, RS_M250B_SLOT_WIDTH_UM, RS_M250B_SNOW_N, RS_M250B_THICK_UM,
    RS_M250B_UPLIFT_N, RS_M250B_WIDTH_UM,
};

#[test]
fn rs_m250b_spec_constants_match_datasheet() {
    assert_eq!(RS_M250B_LEN_UM, 1_540_000);
    assert_eq!(RS_M250B_WIDTH_UM, 760_000);
    assert_eq!(RS_M250B_THICK_UM, 30_000);
    assert_eq!(RS_M250B_UPLIFT_N, 2_810);
    assert_eq!(RS_M250B_SNOW_N, 6_320);
    assert_eq!(RS_M250B_INNER_SPAN_UM, 802_600);
    assert_eq!(RS_M250B_OUTER_SPAN_UM, 1_214_100);
    assert_eq!(RS_M250B_CROSS_WIDTH_UM, 729_000);
    assert_eq!(RS_M250B_SLOT_WIDTH_UM, 7_620);
    assert_eq!(RS_M250B_SLOT_LEN_UM, 10_160);
}

#[test]
fn draft_r2_nogo_vs_r3_load_retention_and_buckling() {
    // Draft r2: plastic load > 0, no metal retention without plastic, 3x25 flat bars (662 N)
    assert!(!check_load_retention(
        RS_M250B_UPLIFT_N,
        1_765,
        0,
        FLAT_BAR_3X25_PAIR_PCR_N,
        0,
        2_810,
        false,
        false,
    ));

    // Even if plastic_load_n == 0, twin 3x25 flat bars (662 N) fail 2x buckling (3,530 N required)
    assert!(!check_load_retention(
        RS_M250B_UPLIFT_N,
        1_765,
        19_000,
        FLAT_BAR_3X25_PAIR_PCR_N,
        10_000,
        0,
        true,
        true,
    ));

    // Ponytail r3: 100% metal load path + independent tether + 25x25x3.2 mm Al angle (37 kN)
    assert!(check_load_retention(
        RS_M250B_UPLIFT_N,
        1_765,
        19_000,
        AL_ANGLE_25X25X3P2_PCR_N,
        10_000,
        0,
        true,
        true,
    ));
}

#[test]
fn rail_pad_stack_and_tilt_step_draft_vs_r3() {
    // Rail max 76.5 mm, 0.5 mm tape, 3.0 mm flat TPU pad, 0.3 mm clear
    // Liner inner >= 78.1 mm, stirrup inner >= 84.1 mm
    assert!(check_rail_pad_stack(76_500, 500, 3_000, 84_100, 78_100, 300));
    assert!(!check_rail_pad_stack(76_500, 500, 3_000, 84_000, 78_100, 300));
    assert!(!check_rail_pad_stack(76_500, 500, 3_000, 84_100, 77_000, 300));

    let t45 = lookup_trig_1e4(45_000).unwrap();
    // Draft r1 (PIV_H = 45 mm) crashes tail into base arm
    assert!(!check_tilt_step(
        45_000, 20_000, 20_000, 20_000, 1_000, 400_000, 360_000, 10_000, 780_000, 20_000,
        t45.cos_hi, t45.sin_hi, t45.sin_lo,
    ));
    // Draft r2 (PIV_H = 50 mm, STRUT = 340 mm) fails 10 mm reach margin (only 7.12 mm)
    assert!(!check_tilt_step(
        50_000, 20_000, 20_000, 20_000, 1_000, 400_000, 340_000, 10_000, 780_000, 20_000,
        t45.cos_hi, t45.sin_hi, t45.sin_lo,
    ));
    // 25 mm edge margin on a 780 mm base arm with 360 mm strut fails at 0 deg (needs 781.5 mm)
    let t0 = lookup_trig_1e4(0).unwrap();
    assert!(!check_tilt_step(
        50_000, 20_000, 20_000, 20_000, 1_000, 400_000, 360_000, 10_000, 780_000, 25_000,
        t0.cos_hi, t0.sin_hi, t0.sin_lo,
    ));
    // Ponytail r3 (PIV_H = 50 mm, STRUT = 360 mm, 20 mm edge margin -> 27.12 mm reach margin) passes all 4 angles
    for deg in [0, 20_000, 35_000, 45_000] {
        let t = lookup_trig_1e4(deg).unwrap();
        assert!(check_tilt_step(
            50_000, 20_000, 20_000, 20_000, 1_000, 400_000, 360_000, 10_000, 780_000, 20_000,
            t.cos_hi, t.sin_hi, t.sin_lo,
        ));
    }
    // Extreme 1 << 63 inputs must not wrap u128 -> u64 and falsely return true
    assert!(!check_tilt_step(
        100,
        1u64 << 63,
        1u64 << 63,
        0,
        0,
        0,
        100,
        0,
        100,
        0,
        10_000,
        10_000,
        0,
    ));
}

#[test]
fn panel_slot_hardware_m6_vs_m5_vs_m8_and_washers() {
    // M6 + >=18 mm OD, >=1.5 mm thick fender washer + galvanic isolation passes RS-M250B 7.62x10.16 slot
    assert!(check_panel_slot_hardware(
        RS_M250B_SLOT_WIDTH_UM,
        RS_M250B_SLOT_LEN_UM,
        6_000,
        18_000,
        1_500,
        true,
    ));
    // M5 (5 mm) rejected
    assert!(!check_panel_slot_hardware(
        RS_M250B_SLOT_WIDTH_UM,
        RS_M250B_SLOT_LEN_UM,
        5_000,
        18_000,
        1_500,
        true,
    ));
    // M8 (8 mm) rejected in un-widened 7.62 mm slot
    assert!(!check_panel_slot_hardware(
        RS_M250B_SLOT_WIDTH_UM,
        RS_M250B_SLOT_LEN_UM,
        8_000,
        20_000,
        2_000,
        true,
    ));
    // M8 passes if slot widened to >= 8.0 mm
    assert!(check_panel_slot_hardware(
        8_200,
        RS_M250B_SLOT_LEN_UM,
        8_000,
        20_000,
        2_000,
        true,
    ));
    // Undersized washer (<18 mm or <= slot_len + 4 mm), thin washer (<1.5 mm), or no galvanic isolation fail
    assert!(!check_panel_slot_hardware(
        RS_M250B_SLOT_WIDTH_UM,
        RS_M250B_SLOT_LEN_UM,
        6_000,
        14_000,
        1_500,
        true,
    ));
    assert!(!check_panel_slot_hardware(
        RS_M250B_SLOT_WIDTH_UM,
        RS_M250B_SLOT_LEN_UM,
        6_000,
        18_000,
        1_200,
        true,
    ));
    assert!(!check_panel_slot_hardware(
        RS_M250B_SLOT_WIDTH_UM,
        RS_M250B_SLOT_LEN_UM,
        6_000,
        18_000,
        1_500,
        false,
    ));
}

#[test]
fn panel_mount_layout_catches_1130mm_outer_cap() {
    // Inner pair (802.6 mm) fits 802.6 mm frame spacing
    assert!(check_panel_mount_layout(
        RS_M250B_INNER_SPAN_UM,
        RS_M250B_OUTER_SPAN_UM,
        802_600,
        false,
        RS_M250B_CROSS_WIDTH_UM,
        25_000,
        800_000,
        20_000,
    ));
    // Legacy params.json 1130 mm cap fails when outer pair (1214.1 mm) is selected
    assert!(!check_panel_mount_layout(
        RS_M250B_INNER_SPAN_UM,
        RS_M250B_OUTER_SPAN_UM,
        1_130_000,
        true,
        RS_M250B_CROSS_WIDTH_UM,
        25_000,
        800_000,
        20_000,
    ));
    assert!(check_panel_mount_layout(
        RS_M250B_INNER_SPAN_UM,
        RS_M250B_OUTER_SPAN_UM,
        1_214_100,
        true,
        RS_M250B_CROSS_WIDTH_UM,
        25_000,
        800_000,
        20_000,
    ));
}

#[test]
fn rail_post_anchor_and_r3_metal_first_rules() {
    // Plastic saddle always rejected
    assert!(!check_rail_post_anchor(
        ArchKind::PlasticSaddle,
        RailCore::SteelInsert,
        PostCore::TimberOrSteel,
        true,
    ));
    // PostLedger (Option B) passes with TimberOrSteel, fails on HollowPvc/Unknown
    assert!(check_rail_post_anchor(
        ArchKind::PostLedger,
        RailCore::HollowVinyl,
        PostCore::TimberOrSteel,
        false,
    ));
    assert!(!check_rail_post_anchor(
        ArchKind::PostLedger,
        RailCore::HollowVinyl,
        PostCore::HollowPvc,
        true,
    ));
    // MetalStirrup (Option A) rejects unanchored HollowVinyl without TimberOrSteel + tether
    assert!(!check_rail_post_anchor(
        ArchKind::MetalStirrup,
        RailCore::HollowVinyl,
        PostCore::TimberOrSteel,
        false,
    ));
    assert!(!check_rail_post_anchor(
        ArchKind::MetalStirrup,
        RailCore::HollowVinyl,
        PostCore::Unknown,
        true,
    ));
    assert!(check_rail_post_anchor(
        ArchKind::MetalStirrup,
        RailCore::HollowVinyl,
        PostCore::TimberOrSteel,
        true,
    ));
    assert!(check_rail_post_anchor(
        ArchKind::MetalStirrup,
        RailCore::SteelInsert,
        PostCore::Unknown,
        true,
    ));
    assert!(!check_rail_post_anchor(
        ArchKind::MetalStirrup,
        RailCore::WoodRail,
        PostCore::TimberOrSteel,
        false,
    ));

    // r3 metal-first config: 37 kN angle strut, 1765 N downforce, 0 deg stow lock, 0 plastic parts, 1 pad, 0.4 mm nozzle
    assert!(check_r3_metal_first_config(
        AL_ANGLE_25X25X3P2_PCR_N,
        1_765,
        true,
        0,
        1,
        400,
    ));
    // Fails without 0 deg stow lock, with plastic load parts, wrong pad count, or 0.6 mm nozzle
    assert!(!check_r3_metal_first_config(
        AL_ANGLE_25X25X3P2_PCR_N,
        1_765,
        false,
        0,
        1,
        400,
    ));
    assert!(!check_r3_metal_first_config(
        AL_ANGLE_25X25X3P2_PCR_N,
        1_765,
        true,
        1,
        1,
        400,
    ));
    assert!(!check_r3_metal_first_config(
        AL_ANGLE_25X25X3P2_PCR_N,
        1_765,
        true,
        0,
        2,
        400,
    ));
    assert!(!check_r3_metal_first_config(
        AL_ANGLE_25X25X3P2_PCR_N,
        1_765,
        true,
        0,
        1,
        600,
    ));
}
