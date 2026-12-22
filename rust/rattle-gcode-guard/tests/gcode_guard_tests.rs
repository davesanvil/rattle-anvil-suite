use rattle_gcode_guard::{
    check_move_um, check_profile_match, check_thermal_and_nozzle, initial_modal_state,
    is_h2c_profile, is_vortek_profile, validate_3mf_envelope, validate_gcode_stream,
    EnvelopeVerdict, ExtruderSlot, FilamentClass, PrinterProfile, StreamVerdict, ThermalVerdict,
    ThreeMfVerdict,
};

fn test_crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn build_zip(entries: &[(&str, &[u8], u16)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();

    for &(name, data, method) in entries {
        let name_bytes = name.as_bytes();
        let crc = test_crc32(data);
        let size = data.len() as u32;
        let local_offset = out.len() as u32;

        // Local file header (30 bytes + name)
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // mtime
        out.extend_from_slice(&0u16.to_le_bytes()); // mdate
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        // Central directory header (46 bytes + name)
        cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes()); // version made by
        cd.extend_from_slice(&20u16.to_le_bytes()); // version needed
        cd.extend_from_slice(&0u16.to_le_bytes()); // flags
        cd.extend_from_slice(&method.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes()); // mtime
        cd.extend_from_slice(&0u16.to_le_bytes()); // mdate
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&size.to_le_bytes());
        cd.extend_from_slice(&size.to_le_bytes());
        cd.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes()); // extra len
        cd.extend_from_slice(&0u16.to_le_bytes()); // comment len
        cd.extend_from_slice(&0u16.to_le_bytes()); // disk start
        cd.extend_from_slice(&0u16.to_le_bytes()); // int attrs
        cd.extend_from_slice(&0u32.to_le_bytes()); // ext attrs
        cd.extend_from_slice(&local_offset.to_le_bytes());
        cd.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = cd.len() as u32;
    out.extend_from_slice(&cd);

    // EOCD (22 bytes)
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    out
}

#[test]
fn test_profile_match_rejects_h2d_and_x1c_on_h2c() {
    assert!(is_h2c_profile(PrinterProfile::H2C_04));
    assert!(is_vortek_profile(PrinterProfile::H2C_06));
    assert!(!is_h2c_profile(PrinterProfile::H2D_04));

    assert!(check_profile_match(PrinterProfile::H2C_04, PrinterProfile::H2C_04));
    assert!(check_profile_match(PrinterProfile::H2C_06, PrinterProfile::H2C_06));
    assert!(!check_profile_match(PrinterProfile::H2C_06, PrinterProfile::H2C_04));
    assert!(!check_profile_match(PrinterProfile::H2D_04, PrinterProfile::H2C_04));
    assert!(!check_profile_match(PrinterProfile::H2D_06, PrinterProfile::H2C_06));
    assert!(!check_profile_match(PrinterProfile::X1C_04, PrinterProfile::H2C_04));
    assert!(!check_profile_match(PrinterProfile::X1C_02, PrinterProfile::H2C_04));
}

#[test]
fn test_move_envelope_and_vortek_rack_keepouts() {
    // Right T0 on H2C: [25_000, 330_000]
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::RightT0, 25_000, 160_000, 10_000),
        EnvelopeVerdict::Ok
    );
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::RightT0, 330_000, 320_000, 325_000),
        EnvelopeVerdict::Ok
    );
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::RightT0, 10_000, 160_000, 10_000),
        EnvelopeVerdict::VortekRackCollision
    );
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::RightT0, 345_000, 160_000, 10_000),
        EnvelopeVerdict::VortekRackCollision
    );

    // Left T1 on H2C: [0, 325_000]
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::LeftT1, 0, 0, 0),
        EnvelopeVerdict::Ok
    );
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::LeftT1, 325_000, 100_000, 5_000),
        EnvelopeVerdict::Ok
    );
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::LeftT1, 326_000, 100_000, 5_000),
        EnvelopeVerdict::VortekRackCollision
    );

    // Unknown slot fails closed to intersection [25_000, 325_000]
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::Unknown, 24_000, 100_000, 0),
        EnvelopeVerdict::VortekRackCollision
    );
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::Unknown, 326_000, 100_000, 0),
        EnvelopeVerdict::VortekRackCollision
    );
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::Unknown, 165_000, 160_000, 10_000),
        EnvelopeVerdict::Ok
    );

    // Y and Z limits
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::RightT0, 100_000, 320_001, 10_000),
        EnvelopeVerdict::OutOfBoundsY
    );
    assert_eq!(
        check_move_um(PrinterProfile::H2C_04, ExtruderSlot::RightT0, 100_000, 100_000, 325_001),
        EnvelopeVerdict::OutOfBoundsZ
    );

    // H2D allows X=345_000 on RightT0 whereas H2C rejects it
    assert_eq!(
        check_move_um(PrinterProfile::H2D_04, ExtruderSlot::RightT0, 345_000, 100_000, 10_000),
        EnvelopeVerdict::Ok
    );
}

#[test]
fn test_thermal_and_nozzle_gates() {
    assert_eq!(
        check_thermal_and_nozzle(FilamentClass::ForbiddenAsaAbs, 600, 260, 100, true),
        ThermalVerdict::ForbiddenMaterial
    );

    // PetGf15: rejects 0.2mm unconditionally, rejects 0.4mm unless allow_04_gf == true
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
    assert_eq!(
        check_thermal_and_nozzle(FilamentClass::PetGf15, 600, 290, 95, false),
        ThermalVerdict::Ok
    );

    // Tpu95A: 0.4mm bumper pad valid
    assert_eq!(
        check_thermal_and_nozzle(FilamentClass::Tpu95A, 400, 230, 45, false),
        ThermalVerdict::Ok
    );
    assert_eq!(
        check_thermal_and_nozzle(FilamentClass::Tpu95A, 400, 260, 45, false),
        ThermalVerdict::NozzleTempOutOfRange
    );
    assert_eq!(
        check_thermal_and_nozzle(FilamentClass::Tpu95A, 400, 230, 75, false),
        ThermalVerdict::BedTempOutOfRange
    );
}

#[test]
fn test_gcode_stream_modal_and_collision_detection() {
    let st = initial_modal_state();
    assert_eq!(st.extruder, ExtruderSlot::Unknown);
    assert!(st.absolute_xyz);
    assert!(st.metric_mm);

    // H2D X345 slice on H2C fails
    let h2d_x345 = b"G90\nG21\nT0\nM109 S230\nM140 S45\nG1 X345.0 Y160.0 Z0.2\n";
    assert_eq!(
        validate_gcode_stream(h2d_x345, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        StreamVerdict::EnvelopeViolation(EnvelopeVerdict::VortekRackCollision)
    );

    // Right extruder X10 Vortek rack collision on H2C
    let right_x10 = b"G90\nG21\nT0\nG1 X10.0 Y120.0 Z0.4\n";
    assert_eq!(
        validate_gcode_stream(right_x10, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        StreamVerdict::EnvelopeViolation(EnvelopeVerdict::VortekRackCollision)
    );

    // Relative G91 overflow across 330 mm
    let rel_overflow = b"G90\nG21\nT0\nG1 X300.0 Y100.0 Z1.0\nG91\nG1 X35.0\n";
    assert_eq!(
        validate_gcode_stream(rel_overflow, PrinterProfile::H2C_04, FilamentClass::Pla, 400, false),
        StreamVerdict::EnvelopeViolation(EnvelopeVerdict::VortekRackCollision)
    );

    // Inch mode G20 conversion (14 in = 355.6 mm > 330 mm)
    let inch_overflow = b"G90\nG20\nT0\nG1 X14.0 Y4.0 Z0.1\n";
    assert_eq!(
        validate_gcode_stream(inch_overflow, PrinterProfile::H2C_04, FilamentClass::Pla, 400, false),
        StreamVerdict::EnvelopeViolation(EnvelopeVerdict::VortekRackCollision)
    );

    // Malformed coordinate -> ParseError
    assert_eq!(
        validate_gcode_stream(b"T0\nG1 Xbad Y10\n", PrinterProfile::H2C_04, FilamentClass::Pla, 400, false),
        StreamVerdict::ParseError
    );

    // Valid H2C 0.4mm TPU bumper pad G-code (including end-of-print M104 S0 / M140 S0)
    let valid_tpu = b"; Porch mount 0.4mm TPU bumper pad\nG90\nG21\nT0\nM140 S45\nM109 S230\nG0 Z5.0\nG1 X120.0 Y140.0 Z0.2\nG1 X200.0 Y180.0 Z0.4\nM104 S0\nM140 S0\n";
    assert_eq!(
        validate_gcode_stream(valid_tpu, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        StreamVerdict::StreamOk
    );

    // Multi-command on one line (`G90 G1 X345.0 Y100.0`)
    assert_eq!(
        validate_gcode_stream(
            b"T0\nG90 G1 X345.0 Y100.0\n",
            PrinterProfile::H2C_04,
            FilamentClass::Pla,
            400,
            false
        ),
        StreamVerdict::EnvelopeViolation(EnvelopeVerdict::VortekRackCollision)
    );

    // N-prefixed line numbers (`N10 G1 X345.0 Y100.0` and `N10 M109 S320`)
    assert_eq!(
        validate_gcode_stream(
            b"T0\nN10 G1 X345.0 Y100.0\n",
            PrinterProfile::H2C_04,
            FilamentClass::Pla,
            400,
            false
        ),
        StreamVerdict::EnvelopeViolation(EnvelopeVerdict::VortekRackCollision)
    );
    assert_eq!(
        validate_gcode_stream(
            b"N10 M109 S320\n",
            PrinterProfile::H2C_04,
            FilamentClass::Pla,
            400,
            false
        ),
        StreamVerdict::ThermalViolation(ThermalVerdict::NozzleTempOutOfRange)
    );

    // Tight token concatenation (`G1X345.0Y100.0` and `M109S320`)
    assert_eq!(
        validate_gcode_stream(
            b"T0\nG1X345.0Y100.0\n",
            PrinterProfile::H2C_04,
            FilamentClass::Pla,
            400,
            false
        ),
        StreamVerdict::EnvelopeViolation(EnvelopeVerdict::VortekRackCollision)
    );
    assert_eq!(
        validate_gcode_stream(
            b"M109S320\n",
            PrinterProfile::H2C_04,
            FilamentClass::Pla,
            400,
            false
        ),
        StreamVerdict::ThermalViolation(ThermalVerdict::NozzleTempOutOfRange)
    );

    // Multi-command move + mode switch on same line (`G90 G1 X300 Y100 G91 G1 X35`)
    assert_eq!(
        validate_gcode_stream(
            b"T0\nG90 G1 X300 Y100 G91 G1 X35\n",
            PrinterProfile::H2C_04,
            FilamentClass::Pla,
            400,
            false
        ),
        StreamVerdict::EnvelopeViolation(EnvelopeVerdict::VortekRackCollision)
    );
}

#[test]
fn test_3mf_rejects_zip_path_traversal_and_unsafe_names() {
    let valid_tpu_gcode = b"G90\nG21\nT0\nM140 S45\nM109 S230\nG1 X140.0 Y140.0 Z0.4\nM104 S0\n";
    let h2c_meta = b"{\"printer_model\":\"Bambu Lab H2C\",\"nozzle_diameter\":\"0.4\"}";

    for bad_name in [
        "../../../etc/passwd",
        "Metadata/plate_../../evil.gcode",
        "/abs/path.gcode",
        "Metadata\\plate_1.gcode",
        "Metadata/has\0nul.gcode",
    ] {
        let bad_zip = build_zip(&[
            ("Metadata/project_settings.config", h2c_meta, 0),
            ("Metadata/plate_1.gcode", valid_tpu_gcode, 0),
            (bad_name, b"payload", 0),
        ]);
        assert_eq!(
            validate_3mf_envelope(
                &bad_zip,
                PrinterProfile::H2C_04,
                FilamentClass::Tpu95A,
                400,
                false
            ),
            ThreeMfVerdict::CorruptZip,
            "expected CorruptZip for unsafe entry {bad_name:?}"
        );
    }
}

#[test]
fn test_3mf_stored_zip_validator_all_cases() {
    let valid_tpu_gcode = b"G90\nG21\nT0\nM140 S45\nM109 S230\nG1 X140.0 Y140.0 Z0.4\nG1 X190.0 Y180.0 Z0.4\nM104 S0\nM140 S0\n";
    let h2c_meta = b"{\"printer_model\":\"Bambu Lab H2C\",\"nozzle_diameter\":\"0.4\",\"printable_area\":[\"0x0\",\"330x0\",\"330x320\",\"0x320\"]}";
    let h2c_slice_info = b"<config><plate><metadata key=\"printer_model_id\" value=\"H2C\"/></plate></config>";

    // 1. Valid H2C 0.4mm TPU bumper pad STORED .3mf passes
    let valid_3mf = build_zip(&[
        ("Metadata/project_settings.config", h2c_meta, 0),
        ("Metadata/slice_info.config", h2c_slice_info, 0),
        ("Metadata/plate_1.gcode", valid_tpu_gcode, 0),
    ]);
    assert_eq!(
        validate_3mf_envelope(&valid_3mf, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::Ok
    );

    // 2. H2D 350x320 (X345) .3mf fails on H2C (ProfileMismatch)
    let h2d_meta = b"{\"printer_model\":\"Bambu Lab H2D\",\"nozzle_diameter\":\"0.4\",\"printable_area\":[\"0x0\",\"350x0\",\"350x320\",\"0x320\"]}";
    let h2d_x345_gcode = b"G90\nG21\nT0\nM109 S230\nG1 X345.0 Y160.0 Z0.4\n";
    let h2d_3mf = build_zip(&[
        ("Metadata/project_settings.config", h2d_meta, 0),
        ("Metadata/plate_1.gcode", h2d_x345_gcode, 0),
    ]);
    assert_eq!(
        validate_3mf_envelope(&h2d_3mf, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::ProfileMismatch
    );

    // 3. Even if metadata claims H2C, X345 or Right-extruder X10 inside plate_1.gcode fails!
    let spoofed_x345_3mf = build_zip(&[
        ("Metadata/project_settings.config", h2c_meta, 0),
        ("Metadata/plate_1.gcode", h2d_x345_gcode, 0),
    ]);
    assert_eq!(
        validate_3mf_envelope(&spoofed_x345_3mf, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::StreamViolation(StreamVerdict::EnvelopeViolation(
            EnvelopeVerdict::VortekRackCollision
        ))
    );

    let right_x10_3mf = build_zip(&[
        ("Metadata/project_settings.config", h2c_meta, 0),
        ("Metadata/plate_1.gcode", b"G90\nG21\nT0\nM109 S230\nG1 X10.0 Y100.0 Z0.4\n", 0),
    ]);
    assert_eq!(
        validate_3mf_envelope(&right_x10_3mf, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::StreamViolation(StreamVerdict::EnvelopeViolation(
            EnvelopeVerdict::VortekRackCollision
        ))
    );

    // 4. Deflated (method = 8) .3mf fails closed with UnsupportedCompression
    let deflated_3mf = build_zip(&[
        ("Metadata/project_settings.config", h2c_meta, 8),
        ("Metadata/plate_1.gcode", valid_tpu_gcode, 8),
    ]);
    assert_eq!(
        validate_3mf_envelope(&deflated_3mf, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::UnsupportedCompression
    );

    // 5. Corrupt ZIP / truncated / tampered byte fails closed with CorruptZip
    assert_eq!(
        validate_3mf_envelope(&valid_3mf[..valid_3mf.len() - 5], PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::CorruptZip
    );
    let mut tampered = valid_3mf.clone();
    tampered[50] ^= 0xff;
    assert_eq!(
        validate_3mf_envelope(&tampered, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::CorruptZip
    );

    // 6. Missing metadata / missing plate gcode fail closed
    let no_meta = build_zip(&[("Metadata/plate_1.gcode", valid_tpu_gcode, 0)]);
    assert_eq!(
        validate_3mf_envelope(&no_meta, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::MissingMetadata
    );
    let no_gcode = build_zip(&[("Metadata/project_settings.config", h2c_meta, 0)]);
    assert_eq!(
        validate_3mf_envelope(&no_gcode, PrinterProfile::H2C_04, FilamentClass::Tpu95A, 400, false),
        ThreeMfVerdict::MissingGcode
    );
}
