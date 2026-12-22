use datumlock_rt::{
    audit_manifold, eval_cylinder_bore_zone, eval_plane_zone, f32_bits_to_um, f32_is_finite,
    f32_le_to_um, is_non_degenerate_tri, parse_binary_stl_header, parse_binary_stl_triangles,
    parse_triangle_at, snap_coord_um, snap_point_um, Axis, CylinderBoreSpec, PlaneZoneSpec,
    PointUm, StlError, TriangleUm, MAX_COORD_UM, MAX_TRIANGLES, MAX_WELD_UM, MIN_WELD_UM,
};

fn build_binary_stl(header: &[u8], tris: &[([f32; 3], [[f32; 3]; 3])]) -> Vec<u8> {
    let mut out = vec![0u8; 80];
    let copy_len = header.len().min(80);
    out[..copy_len].copy_from_slice(&header[..copy_len]);
    out.extend_from_slice(&(tris.len() as u32).to_le_bytes());
    for (n, verts) in tris {
        for c in n {
            out.extend_from_slice(&c.to_le_bytes());
        }
        for v in verts {
            for c in v {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out
}

fn cube_triangles_um(size_um: i64) -> Vec<TriangleUm> {
    let p = |x: i64, y: i64, z: i64| PointUm { x, y, z };
    let v000 = p(0, 0, 0);
    let v100 = p(size_um, 0, 0);
    let v110 = p(size_um, size_um, 0);
    let v010 = p(0, size_um, 0);
    let v001 = p(0, 0, size_um);
    let v101 = p(size_um, 0, size_um);
    let v111 = p(size_um, size_um, size_um);
    let v011 = p(0, size_um, size_um);
    vec![
        // Bottom (-Z)
        TriangleUm { v0: v000, v1: v110, v2: v100 },
        TriangleUm { v0: v000, v1: v010, v2: v110 },
        // Top (+Z)
        TriangleUm { v0: v001, v1: v101, v2: v111 },
        TriangleUm { v0: v001, v1: v111, v2: v011 },
        // Front (-Y)
        TriangleUm { v0: v000, v1: v100, v2: v101 },
        TriangleUm { v0: v000, v1: v101, v2: v001 },
        // Back (+Y)
        TriangleUm { v0: v010, v1: v111, v2: v110 },
        TriangleUm { v0: v010, v1: v011, v2: v111 },
        // Left (-X)
        TriangleUm { v0: v000, v1: v001, v2: v011 },
        TriangleUm { v0: v000, v1: v011, v2: v010 },
        // Right (+X)
        TriangleUm { v0: v100, v1: v110, v2: v111 },
        TriangleUm { v0: v100, v1: v111, v2: v101 },
    ]
}

#[test]
fn test_f32_decoder_exact_and_non_finite() {
    assert_eq!(f32_bits_to_um(0.0f32.to_bits()), Some(0));
    assert_eq!(f32_bits_to_um((-0.0f32).to_bits()), Some(0));
    assert_eq!(f32_bits_to_um(1.0f32.to_bits()), Some(1_000));
    assert_eq!(f32_bits_to_um((-22.5f32).to_bits()), Some(-22_500));
    assert_eq!(f32_bits_to_um(10_000.0f32.to_bits()), Some(MAX_COORD_UM));
    assert_eq!(f32_bits_to_um((-10_000.0f32).to_bits()), Some(-MAX_COORD_UM));
    assert_eq!(f32_bits_to_um(10_001.0f32.to_bits()), None);
    assert_eq!(f32_bits_to_um((-10_001.0f32).to_bits()), None);

    // Subnormal rounds to 0
    assert_eq!(f32_bits_to_um(1u32), Some(0));

    // NaN and Inf fail closed
    assert!(!f32_is_finite(f32::NAN.to_bits()));
    assert!(!f32_is_finite(f32::INFINITY.to_bits()));
    assert_eq!(f32_bits_to_um(f32::NAN.to_bits()), None);
    assert_eq!(f32_bits_to_um(f32::INFINITY.to_bits()), None);
    assert_eq!(f32_bits_to_um(f32::NEG_INFINITY.to_bits()), None);

    let le = (-12.25f32).to_le_bytes();
    assert_eq!(f32_le_to_um(&le, 0), Some(-12_250));
    assert_eq!(f32_le_to_um(&le, 1), None);
}

#[test]
fn test_binary_stl_parser_rejects_malformed_and_accepts_solid_header() {
    assert_eq!(parse_binary_stl_header(&[0u8; 83]), Err(StlError::TooShort));

    let mut zero_buf = vec![0u8; 84];
    assert_eq!(parse_binary_stl_header(&zero_buf), Err(StlError::ZeroTriangles));

    let too_many = (MAX_TRIANGLES as u32 + 1).to_le_bytes();
    zero_buf[80..84].copy_from_slice(&too_many);
    assert_eq!(parse_binary_stl_header(&zero_buf), Err(StlError::TooManyTriangles));

    // Binary STL whose 80-byte header starts with "solid " must still parse as binary
    let raw = build_binary_stl(
        b"solid tricked_ascii_header",
        &[([0.0, 0.0, 1.0], [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]])],
    );
    assert_eq!(parse_binary_stl_header(&raw), Ok(1));
    let tris = parse_binary_stl_triangles(&raw).expect("valid 1-triangle binary STL");
    assert_eq!(tris.len(), 1);
    assert_eq!(tris[0].v1, PointUm { x: 10_000, y: 0, z: 0 });

    // Truncated by 1 byte -> LengthMismatch
    assert_eq!(
        parse_binary_stl_header(&raw[..raw.len() - 1]),
        Err(StlError::LengthMismatch)
    );

    // NaN in normal -> NonFiniteFloat
    let nan_normal = build_binary_stl(
        b"nan normal",
        &[([f32::NAN, 0.0, 1.0], [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]])],
    );
    assert_eq!(parse_triangle_at(&nan_normal, 0), Err(StlError::NonFiniteFloat));

    // Inf in vertex -> NonFiniteFloat
    let inf_vert = build_binary_stl(
        b"inf vert",
        &[([0.0, 0.0, 1.0], [[0.0, 0.0, 0.0], [f32::INFINITY, 0.0, 0.0], [0.0, 1.0, 0.0]])],
    );
    assert_eq!(parse_triangle_at(&inf_vert, 0), Err(StlError::NonFiniteFloat));

    // Out-of-bounds vertex -> OutOfBoundsCoord
    let oob_vert = build_binary_stl(
        b"oob vert",
        &[([0.0, 0.0, 1.0], [[0.0, 0.0, 0.0], [20_000.0, 0.0, 0.0], [0.0, 1.0, 0.0]])],
    );
    assert_eq!(parse_triangle_at(&oob_vert, 0), Err(StlError::OutOfBoundsCoord));
}

#[test]
fn test_manifold_watertight_open_non_manifold_and_degenerate() {
    let cube = cube_triangles_um(20_000);
    let rep = audit_manifold(&cube, MIN_WELD_UM).expect("valid cube");
    assert_eq!(rep.triangle_count, 12);
    assert_eq!(rep.unique_vertices, 8);
    assert_eq!(rep.directed_edges, 36);
    assert_eq!(rep.open_edges, 0);
    assert_eq!(rep.non_manifold_edges, 0);
    assert_eq!(rep.degenerate_triangles, 0);
    assert!(rep.is_watertight);

    // Open-edge mesh (drop 1 triangle)
    let open_rep = audit_manifold(&cube[..11], MIN_WELD_UM).expect("open cube");
    assert_eq!(open_rep.open_edges, 3);
    assert_eq!(open_rep.non_manifold_edges, 0);
    assert!(!open_rep.is_watertight);

    // Non-manifold mesh (duplicate a triangle -> same directed edges twice)
    let mut non_man = cube.clone();
    non_man.push(cube[0]);
    let nm_rep = audit_manifold(&non_man, MIN_WELD_UM).expect("non-manifold cube");
    assert_eq!(nm_rep.non_manifold_edges, 3);
    assert!(!nm_rep.is_watertight);

    // Degenerate collinear triangle
    let collinear = TriangleUm {
        v0: PointUm { x: 0, y: 0, z: 0 },
        v1: PointUm { x: 1_000, y: 0, z: 0 },
        v2: PointUm { x: 2_000, y: 0, z: 0 },
    };
    assert!(!is_non_degenerate_tri(collinear));
    let mut with_degen = cube.clone();
    with_degen.push(collinear);
    let deg_rep = audit_manifold(&with_degen, MIN_WELD_UM).expect("with degen");
    assert_eq!(deg_rep.degenerate_triangles, 1);
    assert!(!deg_rep.is_watertight);

    // Invalid weld tolerance fails closed
    assert_eq!(audit_manifold(&cube, 0), Err(StlError::InvalidWeldTol));
    assert_eq!(audit_manifold(&cube, MAX_WELD_UM + 1), Err(StlError::InvalidWeldTol));

    // Weld snapping merges micro-gap <= weld_um
    let p_a = PointUm { x: 1_005, y: -3, z: 999 };
    assert_eq!(snap_coord_um(p_a.x, 10), 1_000);
    assert_eq!(snap_coord_um(p_a.y, 10), -10);
    assert_eq!(snap_point_um(p_a, 100), PointUm { x: 1_000, y: -100, z: 900 });
}

#[test]
fn test_max_triangles_perf_and_bounds() {
    let base_tri = cube_triangles_um(10_000)[0];
    let max_tris = vec![base_tri; MAX_TRIANGLES];
    let rep = audit_manifold(&max_tris, 1).expect("8192 tris succeeds");
    assert_eq!(rep.triangle_count, MAX_TRIANGLES);
    assert!(!rep.is_watertight);

    let over_tris = vec![base_tri; MAX_TRIANGLES + 1];
    assert_eq!(audit_manifold(&over_tris, 1), Err(StlError::TooManyTriangles));
}

#[test]
fn test_plane_and_cylinder_bore_zones_including_underflow_guards() {
    let cube = cube_triangles_um(12_000);

    let plane_pass = eval_plane_zone(
        &cube,
        PlaneZoneSpec {
            axis: Axis::Z,
            target_um: 12_000,
            capture_band_um: 500,
            max_drift_um: 10,
            min_vertices: 4,
        },
    );
    assert_eq!(plane_pass, (true, 4, 0));

    let plane_fail_drift = eval_plane_zone(
        &cube,
        PlaneZoneSpec {
            axis: Axis::Z,
            target_um: 12_025,
            capture_band_um: 500,
            max_drift_um: 10,
            min_vertices: 4,
        },
    );
    assert_eq!(plane_fail_drift, (false, 4, 25));

    // Cylinder bore test: ring of points at exact radius 11_000 um (dia 22_000 um)
    let ring_tris = vec![
        TriangleUm {
            v0: PointUm { x: 11_000, y: 0, z: 0 },
            v1: PointUm { x: 0, y: 11_000, z: 0 },
            v2: PointUm { x: -11_000, y: 0, z: 0 },
        },
        TriangleUm {
            v0: PointUm { x: 0, y: -11_000, z: 0 },
            v1: PointUm { x: 6_600, y: 8_800, z: 5_000 }, // 6600^2 + 8800^2 = 11000^2 exact!
            v2: PointUm { x: -6_600, y: -8_800, z: 5_000 },
        },
    ];
    let bore_pass = eval_cylinder_bore_zone(
        &ring_tris,
        CylinderBoreSpec {
            axis: Axis::Z,
            c0_um: 0,
            c1_um: 0,
            nominal_dia_um: 22_000,
            radial_band_um: 1_000,
            max_radial_drift_um: 50,
            min_vertices: 6,
        },
    );
    assert_eq!(bore_pass, (true, 6, 0));

    // Out-of-tolerance radial vertex (11_200 > 11_000 + 50)
    let drifted_tris = vec![TriangleUm {
        v0: PointUm { x: 11_200, y: 0, z: 0 },
        v1: PointUm { x: 0, y: 11_000, z: 0 },
        v2: PointUm { x: -11_000, y: 0, z: 0 },
    }];
    let bore_fail = eval_cylinder_bore_zone(
        &drifted_tris,
        CylinderBoreSpec {
            axis: Axis::Z,
            c0_um: 0,
            c1_um: 0,
            nominal_dia_um: 22_000,
            radial_band_um: 1_000,
            max_radial_drift_um: 50,
            min_vertices: 3,
        },
    );
    assert!(!bore_fail.0);
    assert_eq!(bore_fail.1, 3);

    // Underflow guards: radial_band_um > r_nom, max_radial_drift_um > r_nom, r_nom == 0
    assert_eq!(
        eval_cylinder_bore_zone(
            &ring_tris,
            CylinderBoreSpec {
                axis: Axis::Z,
                c0_um: 0,
                c1_um: 0,
                nominal_dia_um: 1, // r_nom = 0
                radial_band_um: 0,
                max_radial_drift_um: 0,
                min_vertices: 1,
            },
        ),
        (false, 0, 0)
    );
    assert_eq!(
        eval_cylinder_bore_zone(
            &ring_tris,
            CylinderBoreSpec {
                axis: Axis::Z,
                c0_um: 0,
                c1_um: 0,
                nominal_dia_um: 2_000, // r_nom = 1_000
                radial_band_um: 1_500, // > r_nom -> must fail closed, never underflow!
                max_radial_drift_um: 50,
                min_vertices: 1,
            },
        ),
        (false, 0, 0)
    );
    assert_eq!(
        eval_cylinder_bore_zone(
            &ring_tris,
            CylinderBoreSpec {
                axis: Axis::Z,
                c0_um: 0,
                c1_um: 0,
                nominal_dia_um: 2_000, // r_nom = 1_000
                radial_band_um: 500,
                max_radial_drift_um: 1_200, // > r_nom -> must fail closed, never underflow!
                min_vertices: 1,
            },
        ),
        (false, 0, 0)
    );
}
