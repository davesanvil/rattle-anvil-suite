//! 1:1 executable Rust mirror of `crates/porch_mount_invariants/src/lib.rt`,
//! dogfooding `anvil_tolstack`.

use anvil_tolstack::{
    ceil_trig_um, floor_trig_um, safety_factor_pass, worst_case_stack_2x,
};

pub const MAX_DIM_UM: u64 = 2_000_000;
pub const MAX_FORCE_N: u64 = 100_000;
pub const TRIG_SCALE: u64 = 10_000;

pub const RS_M250B_LEN_UM: u64 = 1_540_000;
pub const RS_M250B_WIDTH_UM: u64 = 760_000;
pub const RS_M250B_THICK_UM: u64 = 30_000;
pub const RS_M250B_UPLIFT_N: u64 = 2_810;
pub const RS_M250B_SNOW_N: u64 = 6_320;
pub const RS_M250B_INNER_SPAN_UM: u64 = 802_600;
pub const RS_M250B_OUTER_SPAN_UM: u64 = 1_214_100;
pub const RS_M250B_CROSS_WIDTH_UM: u64 = 729_000;
pub const RS_M250B_SLOT_WIDTH_UM: u64 = 7_620;
pub const RS_M250B_SLOT_LEN_UM: u64 = 10_160;
pub const AL_ANGLE_25X25X3P2_PCR_N: u64 = 37_000;
pub const FLAT_BAR_3X25_PAIR_PCR_N: u64 = 662;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchKind {
    PostLedger,
    MetalStirrup,
    PlasticSaddle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailCore {
    HollowVinyl,
    SteelInsert,
    WoodRail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostCore {
    TimberOrSteel,
    HollowPvc,
    Unknown,
}

pub fn check_rail_pad_stack(
    rail_max_um: u64,
    tape_max_um: u64,
    liner_max_um: u64,
    stirrup_inner_min_um: u64,
    liner_inner_min_um: u64,
    min_rail_clear_um: u64,
) -> bool {
    worst_case_stack_2x(
        rail_max_um,
        tape_max_um,
        liner_max_um,
        min_rail_clear_um,
        stirrup_inner_min_um,
    ) && worst_case_stack_2x(
        rail_max_um,
        tape_max_um,
        0,
        min_rail_clear_um,
        liner_inner_min_um,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn check_load_retention(
    design_uplift_n: u64,
    strut_downforce_n: u64,
    metal_path_wll_n: u64,
    strut_euler_pcr_n: u64,
    tether_wll_n: u64,
    plastic_load_n: u64,
    metal_retains_without_plastic: bool,
    tether_bypasses_plastic: bool,
) -> bool {
    plastic_load_n == 0
        && metal_retains_without_plastic
        && tether_bypasses_plastic
        && safety_factor_pass(design_uplift_n, metal_path_wll_n, 2, 1)
        && safety_factor_pass(design_uplift_n, tether_wll_n, 2, 1)
        && safety_factor_pass(strut_downforce_n, strut_euler_pcr_n, 2, 1)
}

#[allow(clippy::too_many_arguments)]
pub fn check_tilt_step(
    piv_h_um: u64,
    arm_half_h_um: u64,
    tail_back_um: u64,
    base_top_z_um: u64,
    min_tail_clear_um: u64,
    a_tilt_um: u64,
    strut_len_um: u64,
    min_reach_margin_um: u64,
    base_arm_len_um: u64,
    edge_margin_um: u64,
    cos_hi_1e4: u64,
    sin_hi_1e4: u64,
    sin_lo_1e4: u64,
) -> bool {
    let tail_drop_um = ((tail_back_um as u128) * (sin_hi_1e4 as u128)
        + (arm_half_h_um as u128) * (cos_hi_1e4 as u128))
        .div_ceil(10_000)
        .min(u64::MAX as u128) as u64;
    if (base_top_z_um as u128) + (min_tail_clear_um as u128) + (tail_drop_um as u128)
        > (piv_h_um as u128)
    {
        return false;
    }
    let ty_hi_um = ceil_trig_um(a_tilt_um, cos_hi_1e4) as u128;
    let tz_hi_um = (piv_h_um as u128) + (ceil_trig_um(a_tilt_um, sin_hi_1e4) as u128);
    let tz_lo_um = (piv_h_um as u128) + (floor_trig_um(a_tilt_um, sin_lo_1e4) as u128);
    if tz_hi_um + (min_reach_margin_um as u128) > (strut_len_um as u128) {
        return false;
    }
    if ty_hi_um + (edge_margin_um as u128) > (base_arm_len_um as u128) {
        return false;
    }
    let rem_y_um = (base_arm_len_um as u128) - (edge_margin_um as u128) - ty_hi_um;
    (strut_len_um as u128).pow(2)
        <= tz_lo_um
            .saturating_mul(tz_lo_um)
            .saturating_add(rem_y_um.saturating_mul(rem_y_um))
}

pub fn check_panel_slot_hardware(
    slot_width_um: u64,
    slot_len_um: u64,
    bolt_dia_um: u64,
    washer_od_um: u64,
    washer_thick_um: u64,
    has_galvanic_isolation: bool,
) -> bool {
    bolt_dia_um >= 6_000
        && bolt_dia_um <= slot_width_um
        && washer_od_um >= 18_000
        && (washer_od_um as u128) > (slot_len_um as u128) + 4_000
        && washer_thick_um >= 1_500
        && has_galvanic_isolation
}

#[allow(clippy::too_many_arguments)]
pub fn check_panel_mount_layout(
    inner_span_um: u64,
    outer_span_um: u64,
    frame_spacing_um: u64,
    use_outer_pair: bool,
    cross_width_um: u64,
    clevis_clear_um: u64,
    tilt_arm_len_um: u64,
    end_margin_um: u64,
) -> bool {
    let required_span_um = if use_outer_pair {
        outer_span_um
    } else {
        inner_span_um
    };
    inner_span_um == RS_M250B_INNER_SPAN_UM
        && outer_span_um == RS_M250B_OUTER_SPAN_UM
        && cross_width_um == RS_M250B_CROSS_WIDTH_UM
        && frame_spacing_um >= required_span_um
        && (clevis_clear_um as u128) + (cross_width_um as u128) + (end_margin_um as u128)
            <= (tilt_arm_len_um as u128)
}

pub fn check_rail_post_anchor(
    arch: ArchKind,
    rail_core: RailCore,
    post_core: PostCore,
    has_metal_tether_to_post: bool,
) -> bool {
    match arch {
        ArchKind::PlasticSaddle => false,
        ArchKind::PostLedger => match post_core {
            PostCore::TimberOrSteel => true,
            PostCore::HollowPvc | PostCore::Unknown => false,
        },
        ArchKind::MetalStirrup => match rail_core {
            RailCore::HollowVinyl => match post_core {
                PostCore::TimberOrSteel => has_metal_tether_to_post,
                PostCore::HollowPvc | PostCore::Unknown => false,
            },
            RailCore::SteelInsert | RailCore::WoodRail => has_metal_tether_to_post,
        },
    }
}

pub fn check_r3_metal_first_config(
    strut_pcr_n: u64,
    max_downforce_n: u64,
    has_stow_lock_0deg: bool,
    plastic_load_parts: u64,
    tpu_bumper_pads: u64,
    nozzle_um: u64,
) -> bool {
    safety_factor_pass(max_downforce_n, strut_pcr_n, 2, 1)
        && has_stow_lock_0deg
        && plastic_load_parts == 0
        && tpu_bumper_pads == 1
        && nozzle_um == 400
}
