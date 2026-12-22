//! Total build-envelope and thermal gate protecting H2C Vortek hardware (`330 x 320 mm`)
//! against legacy H2D (`350 x 320 mm`) slices, Vortek keepout collisions, thermal/nozzle
//! mismatches, and non-STORED or corrupt `.3mf` ZIP archives.
//! 1:1 executable Rust mirror of `crates/rattle-gcode-guard/src/lib.rt`.

pub const H2C_BED_X_UM: i64 = 330_000;
pub const H2C_BED_Y_UM: i64 = 320_000;
pub const H2C_BED_Z_UM: i64 = 325_000;
pub const H2D_BED_X_UM: i64 = 350_000;
pub const X1C_BED_X_UM: i64 = 256_000;
pub const RIGHT_T0_X_MIN_UM: i64 = 25_000;
pub const LEFT_T1_X_MAX_UM: i64 = 325_000;
pub const MAX_GCODE_BYTES: usize = 4_194_304;
pub const MAX_ZIP_BYTES: usize = 16_777_216;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum PrinterProfile {
    H2C_04,
    H2C_06,
    H2D_04,
    H2D_06,
    X1C_02,
    X1C_04,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtruderSlot {
    RightT0,
    LeftT1,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilamentClass {
    Pla,
    Petg,
    Tpu95A,
    PcFr,
    PetGf15,
    ForbiddenAsaAbs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeVerdict {
    Ok,
    OutOfBoundsY,
    OutOfBoundsZ,
    OutOfBoundsX,
    VortekRackCollision,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThermalVerdict {
    Ok,
    ForbiddenMaterial,
    NozzleTooSmall,
    NozzleTempOutOfRange,
    BedTempOutOfRange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GcodeModalState {
    pub extruder: ExtruderSlot,
    pub absolute_xyz: bool,
    pub metric_mm: bool,
    pub cur_x_um: i64,
    pub cur_y_um: i64,
    pub cur_z_um: i64,
    pub max_nozzle_c: u64,
    pub max_bed_c: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamVerdict {
    StreamOk,
    EnvelopeViolation(EnvelopeVerdict),
    ThermalViolation(ThermalVerdict),
    ParseError,
    InputTooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreeMfVerdict {
    Ok,
    ProfileMismatch,
    UnsupportedCompression,
    CorruptZip,
    MissingMetadata,
    MissingGcode,
    StreamViolation(StreamVerdict),
}

pub fn is_h2c_profile(p: PrinterProfile) -> bool {
    matches!(p, PrinterProfile::H2C_04 | PrinterProfile::H2C_06)
}

pub fn is_vortek_profile(p: PrinterProfile) -> bool {
    is_h2c_profile(p)
}

/// Rejects H2D or X1C slices on H2C (and any cross-printer or nozzle mismatch).
pub fn check_profile_match(slice_target: PrinterProfile, active_printer: PrinterProfile) -> bool {
    slice_target == active_printer
}

fn profile_bed_dims_um(profile: PrinterProfile) -> (i64, i64, i64) {
    match profile {
        PrinterProfile::H2C_04 | PrinterProfile::H2C_06 => {
            (H2C_BED_X_UM, H2C_BED_Y_UM, H2C_BED_Z_UM)
        }
        PrinterProfile::H2D_04 | PrinterProfile::H2D_06 => {
            (H2D_BED_X_UM, H2C_BED_Y_UM, H2C_BED_Z_UM)
        }
        PrinterProfile::X1C_02 | PrinterProfile::X1C_04 => {
            (X1C_BED_X_UM, X1C_BED_X_UM, X1C_BED_X_UM)
        }
    }
}

/// Verifies a single `(x, y, z)` micrometer move against bed bounds and Vortek rack keepouts.
pub fn check_move_um(
    profile: PrinterProfile,
    extruder: ExtruderSlot,
    x_um: i64,
    y_um: i64,
    z_um: i64,
) -> EnvelopeVerdict {
    let (_bed_x, bed_y, bed_z) = profile_bed_dims_um(profile);
    if y_um < 0 || y_um > bed_y {
        return EnvelopeVerdict::OutOfBoundsY;
    }
    if z_um < 0 || z_um > bed_z {
        return EnvelopeVerdict::OutOfBoundsZ;
    }

    match profile {
        PrinterProfile::H2C_04 | PrinterProfile::H2C_06 => match extruder {
            ExtruderSlot::RightT0 => {
                if !(RIGHT_T0_X_MIN_UM..=H2C_BED_X_UM).contains(&x_um) {
                    EnvelopeVerdict::VortekRackCollision
                } else {
                    EnvelopeVerdict::Ok
                }
            }
            ExtruderSlot::LeftT1 => {
                if x_um < 0 {
                    EnvelopeVerdict::OutOfBoundsX
                } else if x_um > LEFT_T1_X_MAX_UM {
                    EnvelopeVerdict::VortekRackCollision
                } else {
                    EnvelopeVerdict::Ok
                }
            }
            ExtruderSlot::Unknown => {
                if x_um < 0 {
                    EnvelopeVerdict::OutOfBoundsX
                } else if !(RIGHT_T0_X_MIN_UM..=LEFT_T1_X_MAX_UM).contains(&x_um) {
                    EnvelopeVerdict::VortekRackCollision
                } else {
                    EnvelopeVerdict::Ok
                }
            }
        },
        PrinterProfile::H2D_04 | PrinterProfile::H2D_06 => match extruder {
            ExtruderSlot::RightT0 => {
                if x_um < RIGHT_T0_X_MIN_UM {
                    EnvelopeVerdict::VortekRackCollision
                } else if x_um > H2D_BED_X_UM {
                    EnvelopeVerdict::OutOfBoundsX
                } else {
                    EnvelopeVerdict::Ok
                }
            }
            ExtruderSlot::LeftT1 => {
                if x_um < 0 {
                    EnvelopeVerdict::OutOfBoundsX
                } else if x_um > LEFT_T1_X_MAX_UM {
                    EnvelopeVerdict::VortekRackCollision
                } else {
                    EnvelopeVerdict::Ok
                }
            }
            ExtruderSlot::Unknown => {
                if !(0..=H2D_BED_X_UM).contains(&x_um) {
                    EnvelopeVerdict::OutOfBoundsX
                } else if !(RIGHT_T0_X_MIN_UM..=LEFT_T1_X_MAX_UM).contains(&x_um) {
                    EnvelopeVerdict::VortekRackCollision
                } else {
                    EnvelopeVerdict::Ok
                }
            }
        },
        PrinterProfile::X1C_02 | PrinterProfile::X1C_04 => match extruder {
            ExtruderSlot::LeftT1 => EnvelopeVerdict::OutOfBoundsX,
            ExtruderSlot::RightT0 | ExtruderSlot::Unknown => {
                if !(0..=X1C_BED_X_UM).contains(&x_um) {
                    EnvelopeVerdict::OutOfBoundsX
                } else {
                    EnvelopeVerdict::Ok
                }
            }
        },
    }
}

fn filament_bounds(
    filament: FilamentClass,
    allow_04_gf: bool,
) -> (bool, u64, u64, u64, u64, u64) {
    match filament {
        FilamentClass::Pla => (false, 200, 190, 240, 0, 70),
        FilamentClass::Petg => (false, 200, 220, 270, 60, 90),
        FilamentClass::Tpu95A => (false, 400, 210, 250, 0, 60),
        FilamentClass::PcFr => (false, 200, 260, 300, 90, 115),
        FilamentClass::PetGf15 => {
            let min_noz = if allow_04_gf { 400 } else { 600 };
            (false, min_noz, 270, 310, 80, 110)
        }
        FilamentClass::ForbiddenAsaAbs => (true, 999_999, 0, 0, 0, 0),
    }
}

/// Validates filament material ban (`ForbiddenAsaAbs`), nozzle diameter gate (`PetGf15` / `Tpu95A`),
/// and nozzle/bed temperature envelopes in degrees Celsius.
pub fn check_thermal_and_nozzle(
    filament: FilamentClass,
    nozzle_um: u64,
    nozzle_temp_c: u64,
    bed_temp_c: u64,
    allow_04_gf: bool,
) -> ThermalVerdict {
    let (forbidden, min_noz_um, min_noz_c, max_noz_c, min_bed_c, max_bed_c) =
        filament_bounds(filament, allow_04_gf);
    if forbidden {
        return ThermalVerdict::ForbiddenMaterial;
    }
    if nozzle_um < min_noz_um {
        return ThermalVerdict::NozzleTooSmall;
    }
    if nozzle_temp_c < min_noz_c || nozzle_temp_c > max_noz_c {
        return ThermalVerdict::NozzleTempOutOfRange;
    }
    if bed_temp_c < min_bed_c || bed_temp_c > max_bed_c {
        return ThermalVerdict::BedTempOutOfRange;
    }
    ThermalVerdict::Ok
}

/// Initial G-code modal state (`ExtruderSlot::Unknown`, `G90` absolute XYZ, `G21` metric mm).
pub fn initial_modal_state() -> GcodeModalState {
    GcodeModalState {
        extruder: ExtruderSlot::Unknown,
        absolute_xyz: true,
        metric_mm: true,
        cur_x_um: 0,
        cur_y_um: 0,
        cur_z_um: 0,
        max_nozzle_c: 0,
        max_bed_c: 0,
    }
}

fn is_ascii_ws(b: u8) -> bool {
    b == b' ' || b == b'\t' || b == b'\r' || b == b'\n'
}

fn to_upper_ascii(b: u8) -> u8 {
    if b.is_ascii_lowercase() {
        b - 32
    } else {
        b
    }
}

fn is_ascii_alpha(b: u8) -> bool {
    b.is_ascii_alphabetic()
}

fn parse_decimal_scaled_um(digits: &[u8], scale_per_unit: i128) -> Option<i64> {
    if digits.is_empty() {
        return None;
    }
    let mut i: usize = 0;
    let mut neg = false;
    if digits[0] == b'-' {
        neg = true;
        i = 1;
    } else if digits[0] == b'+' {
        i = 1;
    }
    if i >= digits.len() {
        return None;
    }

    let mut int_part: i128 = 0;
    let mut frac_part: i128 = 0;
    let mut frac_div: i128 = 1;
    let mut seen_dot = false;
    let mut seen_digit = false;

    while i < digits.len() {
        let ch = digits[i];
        if ch == b'.' {
            if seen_dot {
                return None;
            }
            seen_dot = true;
        } else if ch.is_ascii_digit() {
            seen_digit = true;
            let d = (ch - b'0') as i128;
            if !seen_dot {
                if int_part > 1_000_000_000 {
                    return None;
                }
                int_part = int_part * 10 + d;
            } else if frac_div < 1_000_000 {
                frac_part = frac_part * 10 + d;
                frac_div *= 10;
            }
        } else {
            return None;
        }
        i += 1;
    }

    if !seen_digit {
        return None;
    }

    let num = int_part * scale_per_unit * frac_div + frac_part * scale_per_unit;
    let mag = (num + frac_div / 2) / frac_div;
    if mag > i64::MAX as i128 {
        return None;
    }
    let val = if neg { -(mag as i64) } else { mag as i64 };
    Some(val)
}

fn parse_u64_temp(digits: &[u8]) -> Option<u64> {
    match parse_decimal_scaled_um(digits, 1) {
        Some(v) => {
            if v < 0 {
                None
            } else {
                Some(v as u64)
            }
        }
        None => None,
    }
}

fn strip_line_comments_end(line: &[u8]) -> usize {
    let mut i: usize = 0;
    while i < line.len() {
        if line[i] == b';' {
            return i;
        }
        i += 1;
    }
    line.len()
}

fn flush_pending_move(
    profile: PrinterProfile,
    state: &mut GcodeModalState,
    has_x: &mut bool,
    x_opt: Option<i64>,
    y_opt: Option<i64>,
    z_opt: Option<i64>,
) -> EnvelopeVerdict {
    if let Some(arg_x_um) = x_opt {
        state.cur_x_um = if state.absolute_xyz {
            arg_x_um
        } else {
            state.cur_x_um.saturating_add(arg_x_um)
        };
        *has_x = true;
    }
    if let Some(arg_y_um) = y_opt {
        state.cur_y_um = if state.absolute_xyz {
            arg_y_um
        } else {
            state.cur_y_um.saturating_add(arg_y_um)
        };
    }
    if let Some(arg_z_um) = z_opt {
        state.cur_z_um = if state.absolute_xyz {
            arg_z_um
        } else {
            state.cur_z_um.saturating_add(arg_z_um)
        };
    }

    let check_x = if *has_x {
        state.cur_x_um
    } else {
        match profile {
            PrinterProfile::H2C_04
            | PrinterProfile::H2C_06
            | PrinterProfile::H2D_04
            | PrinterProfile::H2D_06 => match state.extruder {
                ExtruderSlot::RightT0 | ExtruderSlot::Unknown => RIGHT_T0_X_MIN_UM,
                ExtruderSlot::LeftT1 => 0,
            },
            PrinterProfile::X1C_02 | PrinterProfile::X1C_04 => 0,
        }
    };
    check_move_um(profile, state.extruder, check_x, state.cur_y_um, state.cur_z_um)
}

/// Validates a G-code byte stream word-by-word against printer envelope, Vortek rack keepouts,
/// and filament/nozzle thermal envelopes (supporting multi-command lines, `N<digits>` prefixes,
/// and tight `G1X...Y...` / `M109S...` tokens).
pub fn validate_gcode_stream(
    gcode: &[u8],
    profile: PrinterProfile,
    filament: FilamentClass,
    nozzle_um: u64,
    allow_04_gf: bool,
) -> StreamVerdict {
    if gcode.len() > MAX_GCODE_BYTES {
        return StreamVerdict::InputTooLarge;
    }

    let (forbidden, min_noz_um, min_noz_c, max_noz_c, min_bed_c, max_bed_c) =
        filament_bounds(filament, allow_04_gf);
    if forbidden {
        return StreamVerdict::ThermalViolation(ThermalVerdict::ForbiddenMaterial);
    }
    if nozzle_um < min_noz_um {
        return StreamVerdict::ThermalViolation(ThermalVerdict::NozzleTooSmall);
    }

    let mut state = initial_modal_state();
    let mut has_x = false;

    let mut pos: usize = 0;
    let total_len = gcode.len();
    while pos < total_len {
        let line_start = pos;
        while pos < total_len && gcode[pos] != b'\n' {
            pos += 1;
        }
        let line_end = pos;
        if pos < total_len && gcode[pos] == b'\n' {
            pos += 1;
        }

        let raw_line = &gcode[line_start..line_end];
        let code_end = strip_line_comments_end(raw_line);
        let line = &raw_line[..code_end];

        let mut cur: usize = 0;
        let mut in_paren = false;
        let mut cmd_kind: u8 = 0;
        let mut moved_xyz = false;
        let mut x_opt: Option<i64> = None;
        let mut y_opt: Option<i64> = None;
        let mut z_opt: Option<i64> = None;

        while cur < line.len() {
            let b = line[cur];
            if in_paren {
                if b == b')' {
                    in_paren = false;
                }
                cur += 1;
                continue;
            }
            if b == b'(' {
                in_paren = true;
                cur += 1;
                continue;
            }
            if is_ascii_ws(b) {
                cur += 1;
                continue;
            }
            if b == b'*' {
                break;
            }
            if !is_ascii_alpha(b) {
                if cmd_kind == 0 {
                    cur += 1;
                    continue;
                }
                return StreamVerdict::ParseError;
            }

            let lead = to_upper_ascii(b);
            cur += 1;
            let val_start = cur;
            while cur < line.len()
                && !is_ascii_ws(line[cur])
                && line[cur] != b'('
                && line[cur] != b'*'
                && !is_ascii_alpha(line[cur])
            {
                cur += 1;
            }
            let val = &line[val_start..cur];

            if lead == b'N' {
                if parse_u64_temp(val).is_none() {
                    return StreamVerdict::ParseError;
                }
            } else if lead == b'G' {
                if cmd_kind == 1 && moved_xyz {
                    let env = flush_pending_move(
                        profile,
                        &mut state,
                        &mut has_x,
                        x_opt,
                        y_opt,
                        z_opt,
                    );
                    if env != EnvelopeVerdict::Ok {
                        return StreamVerdict::EnvelopeViolation(env);
                    }
                    moved_xyz = false;
                    x_opt = None;
                    y_opt = None;
                    z_opt = None;
                }
                let code = match parse_u64_temp(val) {
                    Some(c) => c,
                    None => return StreamVerdict::ParseError,
                };
                if code == 90 {
                    state.absolute_xyz = true;
                    cmd_kind = 0;
                } else if code == 91 {
                    state.absolute_xyz = false;
                    cmd_kind = 0;
                } else if code == 20 {
                    state.metric_mm = false;
                    cmd_kind = 0;
                } else if code == 21 {
                    state.metric_mm = true;
                    cmd_kind = 0;
                } else if code <= 3 {
                    cmd_kind = 1;
                    moved_xyz = false;
                    x_opt = None;
                    y_opt = None;
                    z_opt = None;
                } else {
                    cmd_kind = 0;
                }
            } else if lead == b'M' {
                if cmd_kind == 1 && moved_xyz {
                    let env = flush_pending_move(
                        profile,
                        &mut state,
                        &mut has_x,
                        x_opt,
                        y_opt,
                        z_opt,
                    );
                    if env != EnvelopeVerdict::Ok {
                        return StreamVerdict::EnvelopeViolation(env);
                    }
                    moved_xyz = false;
                    x_opt = None;
                    y_opt = None;
                    z_opt = None;
                }
                let code = match parse_u64_temp(val) {
                    Some(c) => c,
                    None => return StreamVerdict::ParseError,
                };
                if code == 104 || code == 109 {
                    cmd_kind = 2;
                } else if code == 140 || code == 190 {
                    cmd_kind = 3;
                } else {
                    cmd_kind = 0;
                }
            } else if lead == b'T' {
                let tool = match parse_u64_temp(val) {
                    Some(t) => t,
                    None => return StreamVerdict::ParseError,
                };
                if cmd_kind != 2 && cmd_kind != 3 {
                    if cmd_kind == 1 && moved_xyz {
                        let env = flush_pending_move(
                            profile,
                            &mut state,
                            &mut has_x,
                            x_opt,
                            y_opt,
                            z_opt,
                        );
                        if env != EnvelopeVerdict::Ok {
                            return StreamVerdict::EnvelopeViolation(env);
                        }
                        moved_xyz = false;
                        x_opt = None;
                        y_opt = None;
                        z_opt = None;
                    }
                    state.extruder = if tool == 0 {
                        ExtruderSlot::RightT0
                    } else if tool == 1 {
                        ExtruderSlot::LeftT1
                    } else {
                        ExtruderSlot::Unknown
                    };
                    cmd_kind = 0;
                }
            } else if cmd_kind == 1 {
                let unit_scale: i128 = if state.metric_mm { 1_000 } else { 25_400 };
                if lead == b'X' {
                    match parse_decimal_scaled_um(val, unit_scale) {
                        Some(v) => {
                            x_opt = Some(v);
                            moved_xyz = true;
                        }
                        None => return StreamVerdict::ParseError,
                    }
                } else if lead == b'Y' {
                    match parse_decimal_scaled_um(val, unit_scale) {
                        Some(v) => {
                            y_opt = Some(v);
                            moved_xyz = true;
                        }
                        None => return StreamVerdict::ParseError,
                    }
                } else if lead == b'Z' {
                    match parse_decimal_scaled_um(val, unit_scale) {
                        Some(v) => {
                            z_opt = Some(v);
                            moved_xyz = true;
                        }
                        None => return StreamVerdict::ParseError,
                    }
                }
            } else if (cmd_kind == 2 || cmd_kind == 3) && lead == b'S' {
                let temp = match parse_u64_temp(val) {
                    Some(t) => t,
                    None => return StreamVerdict::ParseError,
                };
                if temp > 0 {
                    if cmd_kind == 2 {
                        if temp > state.max_nozzle_c {
                            state.max_nozzle_c = temp;
                        }
                        if temp < min_noz_c || temp > max_noz_c {
                            return StreamVerdict::ThermalViolation(
                                ThermalVerdict::NozzleTempOutOfRange,
                            );
                        }
                    } else {
                        if temp > state.max_bed_c {
                            state.max_bed_c = temp;
                        }
                        if temp < min_bed_c || temp > max_bed_c {
                            return StreamVerdict::ThermalViolation(
                                ThermalVerdict::BedTempOutOfRange,
                            );
                        }
                    }
                }
            }
        }

        if cmd_kind == 1 && moved_xyz {
            let env = flush_pending_move(
                profile,
                &mut state,
                &mut has_x,
                x_opt,
                y_opt,
                z_opt,
            );
            if env != EnvelopeVerdict::Ok {
                return StreamVerdict::EnvelopeViolation(env);
            }
        }
    }

    StreamVerdict::StreamOk
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    if bytes.len() < 2 || offset > bytes.len() - 2 {
        return None;
    }
    Some(u16::from_le_bytes([bytes[offset], bytes[offset + 1]]))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    if bytes.len() < 4 || offset > bytes.len() - 4 {
        return None;
    }
    Some(u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ]))
}

fn bytes_eq(a: &[u8], b: &[u8]) -> bool {
    a == b
}

fn bytes_starts_with(haystack: &[u8], prefix: &[u8]) -> bool {
    haystack.starts_with(prefix)
}

fn bytes_ends_with(haystack: &[u8], suffix: &[u8]) -> bool {
    haystack.ends_with(suffix)
}

fn bytes_contains_ci(haystack: &[u8], needle_upper: &[u8]) -> bool {
    if needle_upper.is_empty() {
        return true;
    }
    if haystack.len() < needle_upper.len() {
        return false;
    }
    let limit = haystack.len() - needle_upper.len();
    let mut i: usize = 0;
    while i <= limit {
        let mut j: usize = 0;
        let mut matched = true;
        while j < needle_upper.len() {
            if to_upper_ascii(haystack[i + j]) != needle_upper[j] {
                matched = false;
                break;
            }
            j += 1;
        }
        if matched {
            return true;
        }
        i += 1;
    }
    false
}

fn is_safe_zip_entry_name(name: &[u8]) -> bool {
    if name.is_empty() || name[0] == b'/' {
        return false;
    }
    let mut seg_start: usize = 0;
    let mut i: usize = 0;
    while i <= name.len() {
        if i == name.len() || name[i] == b'/' {
            let seg = &name[seg_start..i];
            if seg == b".." {
                return false;
            }
            seg_start = i + 1;
        } else if name[i] == b'\\' || name[i] == 0 {
            return false;
        }
        i += 1;
    }
    true
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    let mut i: usize = 0;
    while i < data.len() {
        crc ^= data[i] as u32;
        let mut bit: u32 = 0;
        while bit < 8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
            bit += 1;
        }
        i += 1;
    }
    !crc
}

fn detect_metadata_profile(
    meta: &[u8],
    active_printer: PrinterProfile,
) -> Option<PrinterProfile> {
    let has_02 = bytes_contains_ci(meta, b"0.2");
    let has_04 = bytes_contains_ci(meta, b"0.4");
    let has_06 = bytes_contains_ci(meta, b"0.6");

    if bytes_contains_ci(meta, b"H2D") || bytes_contains_ci(meta, b"350X320") {
        if has_06 && !has_04 {
            return Some(PrinterProfile::H2D_06);
        }
        return Some(PrinterProfile::H2D_04);
    }
    if bytes_contains_ci(meta, b"H2C") || bytes_contains_ci(meta, b"330X320") {
        if has_06 && !has_04 {
            return Some(PrinterProfile::H2C_06);
        }
        if has_04 && !has_06 {
            return Some(PrinterProfile::H2C_04);
        }
        return match active_printer {
            PrinterProfile::H2C_06 => Some(PrinterProfile::H2C_06),
            _ => Some(PrinterProfile::H2C_04),
        };
    }
    if bytes_contains_ci(meta, b"X1C")
        || bytes_contains_ci(meta, b"X1 CARBON")
        || bytes_contains_ci(meta, b"X1-CARBON")
        || bytes_contains_ci(meta, b"256X256")
    {
        if has_02 && !has_04 {
            return Some(PrinterProfile::X1C_02);
        }
        return Some(PrinterProfile::X1C_04);
    }
    None
}

fn find_eocd_offset(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 22 {
        return None;
    }
    let max_back: usize = bytes.len().saturating_sub(65_557);
    let mut pos: usize = bytes.len() - 22;
    loop {
        if bytes[pos] == 0x50
            && bytes[pos + 1] == 0x4b
            && bytes[pos + 2] == 0x05
            && bytes[pos + 3] == 0x06
        {
            if let Some(comment_len) = read_u16_le(bytes, pos + 20) {
                if pos + 22 + (comment_len as usize) == bytes.len() {
                    return Some(pos);
                }
            }
        }
        if pos == max_back {
            break;
        }
        pos -= 1;
    }
    None
}

/// Zero-dependency STORED (`compression_method == 0`) `.3mf` ZIP envelope validator.
/// Fails closed on corrupt headers, size/CRC mismatches, `compression_method != 0`
/// (`UnsupportedCompression`), mismatched `printer_model` / `printable_area`, missing plates,
/// or any G-code envelope/thermal violation.
pub fn validate_3mf_envelope(
    bytes: &[u8],
    active_printer: PrinterProfile,
    filament: FilamentClass,
    nozzle_um: u64,
    allow_04_gf: bool,
) -> ThreeMfVerdict {
    if bytes.len() < 22 || bytes.len() > MAX_ZIP_BYTES {
        return ThreeMfVerdict::CorruptZip;
    }
    let eocd_pos = match find_eocd_offset(bytes) {
        Some(p) => p,
        None => return ThreeMfVerdict::CorruptZip,
    };

    let disk_num = match read_u16_le(bytes, eocd_pos + 4) {
        Some(v) => v,
        None => return ThreeMfVerdict::CorruptZip,
    };
    let cd_disk = match read_u16_le(bytes, eocd_pos + 6) {
        Some(v) => v,
        None => return ThreeMfVerdict::CorruptZip,
    };
    let entries_disk = match read_u16_le(bytes, eocd_pos + 8) {
        Some(v) => v,
        None => return ThreeMfVerdict::CorruptZip,
    };
    let entries_total = match read_u16_le(bytes, eocd_pos + 10) {
        Some(v) => v,
        None => return ThreeMfVerdict::CorruptZip,
    };
    let cd_size = match read_u32_le(bytes, eocd_pos + 12) {
        Some(v) => v as usize,
        None => return ThreeMfVerdict::CorruptZip,
    };
    let cd_offset = match read_u32_le(bytes, eocd_pos + 16) {
        Some(v) => v as usize,
        None => return ThreeMfVerdict::CorruptZip,
    };

    if disk_num != 0 || cd_disk != 0 || entries_disk != entries_total || entries_total == 0 {
        return ThreeMfVerdict::CorruptZip;
    }
    let cd_end = match cd_offset.checked_add(cd_size) {
        Some(end) => end,
        None => return ThreeMfVerdict::CorruptZip,
    };
    if cd_end > eocd_pos {
        return ThreeMfVerdict::CorruptZip;
    }

    let mut cd_cursor = cd_offset;
    let mut saw_metadata = false;
    let mut identified_profile = false;
    let mut profile_mismatch = false;
    let mut plate_count: usize = 0;
    let mut first_stream_err: Option<StreamVerdict> = None;

    let mut entry_idx: u16 = 0;
    while entry_idx < entries_total {
        if cd_cursor + 46 > cd_end {
            return ThreeMfVerdict::CorruptZip;
        }
        if bytes[cd_cursor] != 0x50
            || bytes[cd_cursor + 1] != 0x4b
            || bytes[cd_cursor + 2] != 0x01
            || bytes[cd_cursor + 3] != 0x02
        {
            return ThreeMfVerdict::CorruptZip;
        }

        let flags = match read_u16_le(bytes, cd_cursor + 8) {
            Some(v) => v,
            None => return ThreeMfVerdict::CorruptZip,
        };
        let method = match read_u16_le(bytes, cd_cursor + 10) {
            Some(v) => v,
            None => return ThreeMfVerdict::CorruptZip,
        };
        let crc32 = match read_u32_le(bytes, cd_cursor + 16) {
            Some(v) => v,
            None => return ThreeMfVerdict::CorruptZip,
        };
        let comp_size = match read_u32_le(bytes, cd_cursor + 20) {
            Some(v) => v as usize,
            None => return ThreeMfVerdict::CorruptZip,
        };
        let uncomp_size = match read_u32_le(bytes, cd_cursor + 24) {
            Some(v) => v as usize,
            None => return ThreeMfVerdict::CorruptZip,
        };
        let name_len = match read_u16_le(bytes, cd_cursor + 28) {
            Some(v) => v as usize,
            None => return ThreeMfVerdict::CorruptZip,
        };
        let extra_len = match read_u16_le(bytes, cd_cursor + 30) {
            Some(v) => v as usize,
            None => return ThreeMfVerdict::CorruptZip,
        };
        let comment_len = match read_u16_le(bytes, cd_cursor + 32) {
            Some(v) => v as usize,
            None => return ThreeMfVerdict::CorruptZip,
        };
        let local_offset = match read_u32_le(bytes, cd_cursor + 42) {
            Some(v) => v as usize,
            None => return ThreeMfVerdict::CorruptZip,
        };

        if (flags & 0x0001) != 0 || (flags & 0x0008) != 0 || name_len == 0 {
            return ThreeMfVerdict::CorruptZip;
        }
        if method != 0 {
            return ThreeMfVerdict::UnsupportedCompression;
        }
        if comp_size != uncomp_size {
            return ThreeMfVerdict::CorruptZip;
        }

        let name_start = cd_cursor + 46;
        let name_end = match name_start.checked_add(name_len) {
            Some(v) => v,
            None => return ThreeMfVerdict::CorruptZip,
        };
        let next_cd = match name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
        {
            Some(v) => v,
            None => return ThreeMfVerdict::CorruptZip,
        };
        if next_cd > cd_end {
            return ThreeMfVerdict::CorruptZip;
        }
        let cd_name = &bytes[name_start..name_end];
        if !is_safe_zip_entry_name(cd_name) {
            return ThreeMfVerdict::CorruptZip;
        }

        if local_offset + 30 > cd_offset {
            return ThreeMfVerdict::CorruptZip;
        }
        if bytes[local_offset] != 0x50
            || bytes[local_offset + 1] != 0x4b
            || bytes[local_offset + 2] != 0x03
            || bytes[local_offset + 3] != 0x04
        {
            return ThreeMfVerdict::CorruptZip;
        }
        let lfh_method = match read_u16_le(bytes, local_offset + 8) {
            Some(v) => v,
            None => return ThreeMfVerdict::CorruptZip,
        };
        if lfh_method != 0 {
            return ThreeMfVerdict::UnsupportedCompression;
        }
        let lfh_name_len = match read_u16_le(bytes, local_offset + 26) {
            Some(v) => v as usize,
            None => return ThreeMfVerdict::CorruptZip,
        };
        let lfh_extra_len = match read_u16_le(bytes, local_offset + 28) {
            Some(v) => v as usize,
            None => return ThreeMfVerdict::CorruptZip,
        };
        if lfh_name_len != name_len {
            return ThreeMfVerdict::CorruptZip;
        }
        let lfh_name_start = local_offset + 30;
        let lfh_name_end = match lfh_name_start.checked_add(lfh_name_len) {
            Some(v) => v,
            None => return ThreeMfVerdict::CorruptZip,
        };
        if lfh_name_end > cd_offset {
            return ThreeMfVerdict::CorruptZip;
        }
        let lfh_name = &bytes[lfh_name_start..lfh_name_end];
        if !is_safe_zip_entry_name(lfh_name) || !bytes_eq(cd_name, lfh_name) {
            return ThreeMfVerdict::CorruptZip;
        }

        let data_start = match lfh_name_end.checked_add(lfh_extra_len) {
            Some(v) => v,
            None => return ThreeMfVerdict::CorruptZip,
        };
        let data_end = match data_start.checked_add(comp_size) {
            Some(v) => v,
            None => return ThreeMfVerdict::CorruptZip,
        };
        if data_end > cd_offset {
            return ThreeMfVerdict::CorruptZip;
        }
        let payload = &bytes[data_start..data_end];
        if crc32_ieee(payload) != crc32 {
            return ThreeMfVerdict::CorruptZip;
        }

        if bytes_eq(cd_name, b"Metadata/project_settings.config")
            || bytes_eq(cd_name, b"Metadata/slice_info.config")
        {
            saw_metadata = true;
            if let Some(target_prof) = detect_metadata_profile(payload, active_printer) {
                identified_profile = true;
                if !check_profile_match(target_prof, active_printer) {
                    profile_mismatch = true;
                }
            }
        } else if bytes_starts_with(cd_name, b"Metadata/plate_")
            && bytes_ends_with(cd_name, b".gcode")
        {
            plate_count += 1;
            let sv = validate_gcode_stream(payload, active_printer, filament, nozzle_um, allow_04_gf);
            if sv != StreamVerdict::StreamOk && first_stream_err.is_none() {
                first_stream_err = Some(sv);
            }
        }

        cd_cursor = next_cd;
        entry_idx += 1;
    }

    if cd_cursor != cd_end {
        return ThreeMfVerdict::CorruptZip;
    }
    if !saw_metadata || !identified_profile {
        return ThreeMfVerdict::MissingMetadata;
    }
    if profile_mismatch {
        return ThreeMfVerdict::ProfileMismatch;
    }
    if plate_count == 0 {
        return ThreeMfVerdict::MissingGcode;
    }
    match first_stream_err {
        Some(sv) => ThreeMfVerdict::StreamViolation(sv),
        None => ThreeMfVerdict::Ok,
    }
}
