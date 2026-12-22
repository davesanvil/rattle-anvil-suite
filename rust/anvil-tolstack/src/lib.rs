//! 1:1 executable Rust mirror of `crates/anvil-tolstack/src/lib.rt`.
//! Pure integer SI physical-unit kernel (`um`, `N`, `mdeg`), worst-case tolerance stackup,
//! rational safety-factor gate, and sound `1e4` interval trigonometry.

pub const MAX_DIM_UM: u64 = 2_000_000;
pub const MAX_FORCE_N: u64 = 100_000;
pub const MAX_MILLIDEG: u64 = 360_000;
pub const TRIG_SCALE: u64 = 10_000;

/// Length in micrometers (`1 mm = 1_000 um`), bounded to `MAX_DIM_UM`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Um {
    pub val: u64,
}

impl Um {
    pub fn new(val: u64) -> Option<Um> {
        if val <= MAX_DIM_UM {
            Some(Um { val })
        } else {
            None
        }
    }
}

/// Force in Newtons (`N`), bounded to `MAX_FORCE_N`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Newton {
    pub val: u64,
}

impl Newton {
    pub fn new(val: u64) -> Option<Newton> {
        if val <= MAX_FORCE_N {
            Some(Newton { val })
        } else {
            None
        }
    }
}

/// Angle in millidegrees (`1 deg = 1_000 mdeg`), bounded to `MAX_MILLIDEG`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Millideg {
    pub val: u64,
}

impl Millideg {
    pub fn new(val: u64) -> Option<Millideg> {
        if val <= MAX_MILLIDEG {
            Some(Millideg { val })
        } else {
            None
        }
    }
}

/// Asymmetric engineering tolerance band in micrometers (`nom - minus ..= nom + plus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToleranceBand {
    pub nom_um: u64,
    pub minus_um: u64,
    pub plus_um: u64,
}

impl ToleranceBand {
    pub fn new(nom_um: u64, minus_um: u64, plus_um: u64) -> Option<ToleranceBand> {
        if minus_um <= nom_um && plus_um <= MAX_DIM_UM && nom_um <= MAX_DIM_UM - plus_um {
            Some(ToleranceBand {
                nom_um,
                minus_um,
                plus_um,
            })
        } else {
            None
        }
    }
}

/// Sound fixed-point trigonometric interval bounds scaled by `10_000`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrigBounds1e4 {
    pub cos_lo: u64,
    pub cos_hi: u64,
    pub sin_lo: u64,
    pub sin_hi: u64,
}

impl TrigBounds1e4 {
    pub fn new(cos_lo: u64, cos_hi: u64, sin_lo: u64, sin_hi: u64) -> Option<TrigBounds1e4> {
        if cos_lo <= cos_hi && cos_hi <= TRIG_SCALE && sin_lo <= sin_hi && sin_hi <= TRIG_SCALE {
            Some(TrigBounds1e4 {
                cos_lo,
                cos_hi,
                sin_lo,
                sin_hi,
            })
        } else {
            None
        }
    }
}

pub fn band_min_um(b: ToleranceBand) -> u64 {
    b.nom_um.saturating_sub(b.minus_um)
}

pub fn band_max_um(b: ToleranceBand) -> u64 {
    b.nom_um.saturating_add(b.plus_um)
}

pub fn worst_case_clearance_um(outer_min_um: u64, inner_max_um: u64) -> Option<u64> {
    if outer_min_um >= inner_max_um {
        Some(outer_min_um - inner_max_um)
    } else {
        None
    }
}

pub fn has_clearance(outer: ToleranceBand, inner: ToleranceBand, min_clear_um: u64) -> bool {
    let outer_min = band_min_um(outer) as u128;
    let inner_max = band_max_um(inner) as u128;
    inner_max + (min_clear_um as u128) <= outer_min
}

pub fn worst_case_stack_2x(
    rail_max_um: u64,
    layer_a_max_um: u64,
    layer_b_max_um: u64,
    min_clear_um: u64,
    outer_min_um: u64,
) -> bool {
    let required = (rail_max_um as u128)
        + 2 * ((layer_a_max_um as u128) + (layer_b_max_um as u128) + (min_clear_um as u128));
    (outer_min_um as u128) >= required
}

pub fn safety_factor_pass(load_n: u64, capacity_n: u64, sf_num: u64, sf_den: u64) -> bool {
    if load_n == 0 || sf_num == 0 || sf_den == 0 {
        return false;
    }
    (load_n as u128) * (sf_num as u128) <= (capacity_n as u128) * (sf_den as u128)
}

pub fn ceil_trig_um(dist_um: u64, scale_1e4: u64) -> u64 {
    let val = ((dist_um as u128) * (scale_1e4 as u128)).div_ceil(10_000);
    val.min(u64::MAX as u128) as u64
}

pub fn floor_trig_um(dist_um: u64, scale_1e4: u64) -> u64 {
    let val = ((dist_um as u128) * (scale_1e4 as u128)) / 10_000;
    val.min(u64::MAX as u128) as u64
}

pub fn lookup_trig_1e4(angle_mdeg: u64) -> Option<TrigBounds1e4> {
    match angle_mdeg {
        0 => Some(TrigBounds1e4 {
            cos_lo: 10_000,
            cos_hi: 10_000,
            sin_lo: 0,
            sin_hi: 0,
        }),
        20_000 => Some(TrigBounds1e4 {
            cos_lo: 9_396,
            cos_hi: 9_397,
            sin_lo: 3_420,
            sin_hi: 3_421,
        }),
        35_000 => Some(TrigBounds1e4 {
            cos_lo: 8_191,
            cos_hi: 8_192,
            sin_lo: 5_735,
            sin_hi: 5_736,
        }),
        45_000 => Some(TrigBounds1e4 {
            cos_lo: 7_071,
            cos_hi: 7_072,
            sin_lo: 7_071,
            sin_hi: 7_072,
        }),
        60_000 => Some(TrigBounds1e4 {
            cos_lo: 5_000,
            cos_hi: 5_000,
            sin_lo: 8_660,
            sin_hi: 8_661,
        }),
        90_000 => Some(TrigBounds1e4 {
            cos_lo: 0,
            cos_hi: 0,
            sin_lo: 10_000,
            sin_hi: 10_000,
        }),
        _ => None,
    }
}
