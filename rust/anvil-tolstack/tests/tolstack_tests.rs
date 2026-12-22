use anvil_tolstack::{
    band_max_um, band_min_um, ceil_trig_um, floor_trig_um, has_clearance, lookup_trig_1e4,
    safety_factor_pass, worst_case_clearance_um, worst_case_stack_2x, Millideg, Newton,
    ToleranceBand, TrigBounds1e4, Um, MAX_DIM_UM, MAX_FORCE_N, MAX_MILLIDEG, TRIG_SCALE,
};

#[test]
fn checked_unit_constructors_enforce_bounds() {
    assert_eq!(Um::new(0), Some(Um { val: 0 }));
    assert_eq!(Um::new(MAX_DIM_UM), Some(Um { val: MAX_DIM_UM }));
    assert_eq!(Um::new(MAX_DIM_UM + 1), None);

    assert_eq!(Newton::new(MAX_FORCE_N), Some(Newton { val: MAX_FORCE_N }));
    assert_eq!(Newton::new(MAX_FORCE_N + 1), None);

    assert_eq!(
        Millideg::new(MAX_MILLIDEG),
        Some(Millideg { val: MAX_MILLIDEG })
    );
    assert_eq!(Millideg::new(MAX_MILLIDEG + 1), None);
}

#[test]
fn tolerance_band_bounds_and_clearance() {
    assert_eq!(ToleranceBand::new(100, 101, 0), None);
    assert_eq!(ToleranceBand::new(MAX_DIM_UM, 0, 1), None);
    assert_eq!(ToleranceBand::new(u64::MAX, 0, 10), None);

    let outer = ToleranceBand::new(82_000, 300, 300).unwrap();
    let inner = ToleranceBand::new(76_200, 300, 300).unwrap();
    assert_eq!(band_min_um(outer), 81_700);
    assert_eq!(band_max_um(inner), 76_500);
    assert_eq!(worst_case_clearance_um(81_700, 76_500), Some(5_200));
    assert_eq!(worst_case_clearance_um(76_499, 76_500), None);

    assert!(has_clearance(outer, inner, 5_200));
    assert!(!has_clearance(outer, inner, 5_201));
}

#[test]
fn symmetric_2x_stack_check() {
    // 76.5 mm rail + 2 * (0.5 mm tape + 3.0 mm TPU pad + 0.3 mm clear) = 84.1 mm
    assert!(worst_case_stack_2x(76_500, 500, 3_000, 300, 84_100));
    assert!(!worst_case_stack_2x(76_500, 500, 3_000, 300, 84_099));
}

#[test]
fn rational_safety_factor_gate() {
    assert!(!safety_factor_pass(0, 10_000, 2, 1));
    assert!(!safety_factor_pass(1_000, 10_000, 0, 1));
    assert!(!safety_factor_pass(10_000, 1_000, 0, 1));
    assert!(!safety_factor_pass(1_000, 10_000, 2, 0));
    assert!(safety_factor_pass(2_810, 5_620, 2, 1));
    assert!(!safety_factor_pass(2_810, 5_619, 2, 1));
    // 1.5x safety factor (3 / 2)
    assert!(safety_factor_pass(2_000, 3_000, 3, 2));
    assert!(!safety_factor_pass(2_001, 3_000, 3, 2));
}

#[test]
fn trig_bounds_and_rounding_soundness() {
    assert_eq!(
        TrigBounds1e4::new(7_072, 7_071, 7_071, 7_072),
        None
    );
    assert_eq!(
        TrigBounds1e4::new(0, TRIG_SCALE + 1, 0, 0),
        None
    );

    for deg in [0, 20_000, 35_000, 45_000, 60_000, 90_000] {
        let t = lookup_trig_1e4(deg).expect("supported angle");
        assert!(t.cos_lo <= t.cos_hi && t.cos_hi <= TRIG_SCALE);
        assert!(t.sin_lo <= t.sin_hi && t.sin_hi <= TRIG_SCALE);
        // Soundness check: cos^2 + sin^2 brackets 1.0^2 = 1e8
        let sum_lo = (t.cos_lo as u128).pow(2) + (t.sin_lo as u128).pow(2);
        let sum_hi = (t.cos_hi as u128).pow(2) + (t.sin_hi as u128).pow(2);
        assert!(sum_lo <= 100_000_000);
        assert!(sum_hi >= 100_000_000);
    }
    assert_eq!(lookup_trig_1e4(15_000), None);
    assert_eq!(lookup_trig_1e4(180_000), None);

    // 400_000 um * 0.7071..0.7072 -> floor 282_840, ceil 282_880
    let t45 = lookup_trig_1e4(45_000).unwrap();
    assert_eq!(floor_trig_um(400_000, t45.sin_lo), 282_840);
    assert_eq!(ceil_trig_um(400_000, t45.sin_hi), 282_880);
    assert_eq!(ceil_trig_um(1, 1), 1);
    assert_eq!(floor_trig_um(1, 9_999), 0);
}
