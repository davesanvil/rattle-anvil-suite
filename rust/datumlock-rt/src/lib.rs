//! Pure-integer binary STL metrology and half-edge watertight manifold gate (`Float`-free).
//! 1:1 executable Rust mirror of `crates/datumlock-rt/src/lib.rt`.

pub const MAX_TRIANGLES: usize = 8_192;
pub const MAX_EDGES: usize = 24_576;
pub const MAX_COORD_UM: i64 = 10_000_000;
pub const MIN_WELD_UM: i64 = 1;
pub const MAX_WELD_UM: i64 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointUm {
    pub x: i64,
    pub y: i64,
    pub z: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriangleUm {
    pub v0: PointUm,
    pub v1: PointUm,
    pub v2: PointUm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManifoldReport {
    pub triangle_count: usize,
    pub unique_vertices: usize,
    pub directed_edges: usize,
    pub open_edges: usize,
    pub non_manifold_edges: usize,
    pub degenerate_triangles: usize,
    pub is_watertight: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaneZoneSpec {
    pub axis: Axis,
    pub target_um: i64,
    pub capture_band_um: u64,
    pub max_drift_um: u64,
    pub min_vertices: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CylinderBoreSpec {
    pub axis: Axis,
    pub c0_um: i64,
    pub c1_um: i64,
    pub nominal_dia_um: u64,
    pub radial_band_um: u64,
    pub max_radial_drift_um: u64,
    pub min_vertices: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StlError {
    TooShort,
    LengthMismatch,
    ZeroTriangles,
    TooManyTriangles,
    NonFiniteFloat,
    OutOfBoundsCoord,
    InvalidWeldTol,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CanonEdge {
    u: PointUm,
    v: PointUm,
    fwd: bool,
}

/// Returns `true` iff IEEE-754 `f32` bits represent a finite number (exponent != 0xff).
pub fn f32_is_finite(bits: u32) -> bool {
    ((bits >> 23) & 0xff) != 0xff
}

/// Decodes IEEE-754 `f32` bit representation (in millimeters) to `i64` micrometers
/// using exact pure-integer arithmetic and round-to-nearest-even.
/// Rejects `NaN`, `±Inf`, and magnitudes exceeding `MAX_COORD_UM` (`±10 m`).
pub fn f32_bits_to_um(bits: u32) -> Option<i64> {
    let sign = (bits >> 31) & 1;
    let exp = ((bits >> 23) & 0xff) as i32;
    let frac = bits & 0x7f_ffff;

    if exp == 0xff {
        return None;
    }
    if exp == 0 {
        return Some(0);
    }

    let unbiased_exp = exp - 127 - 23;
    if unbiased_exp > -9 {
        return None;
    }
    if unbiased_exp < -34 {
        return Some(0);
    }

    let mantissa: u64 = (1u64 << 23) | (frac as u64);
    let shift: u32 = (-unbiased_exp) as u32;
    let num: u64 = mantissa * 1_000;
    let denom: u64 = 1u64 << shift;
    let q: u64 = num / denom;
    let rem: u64 = num % denom;
    let half: u64 = denom >> 1;
    let mag: u64 = if rem > half || (rem == half && (q & 1) == 1) {
        q + 1
    } else {
        q
    };

    if mag > MAX_COORD_UM as u64 {
        return None;
    }

    let signed: i64 = if sign == 1 {
        -(mag as i64)
    } else {
        mag as i64
    };
    Some(signed)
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

/// Decodes 4 little-endian IEEE-754 `f32` bytes at `offset` into `i64` micrometers.
pub fn f32_le_to_um(bytes: &[u8], offset: usize) -> Option<i64> {
    match read_u32_le(bytes, offset) {
        Some(bits) => f32_bits_to_um(bits),
        None => None,
    }
}

/// Parses an 84-byte binary STL header (`80`-byte header + `u32` LE triangle count),
/// enforcing `0 < n_tri <= MAX_TRIANGLES` and exact `bytes.len() == 84 + 50 * n_tri`.
pub fn parse_binary_stl_header(bytes: &[u8]) -> Result<usize, StlError> {
    if bytes.len() < 84 {
        return Err(StlError::TooShort);
    }
    let n_u32 = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]);
    let n = n_u32 as usize;
    if n == 0 {
        return Err(StlError::ZeroTriangles);
    }
    if n > MAX_TRIANGLES {
        return Err(StlError::TooManyTriangles);
    }
    let expected_len = 84 + 50 * n;
    if bytes.len() != expected_len {
        return Err(StlError::LengthMismatch);
    }
    Ok(n)
}

fn parse_coord_le(bytes: &[u8], offset: usize) -> Result<i64, StlError> {
    let bits = match read_u32_le(bytes, offset) {
        Some(b) => b,
        None => return Err(StlError::TooShort),
    };
    if !f32_is_finite(bits) {
        return Err(StlError::NonFiniteFloat);
    }
    match f32_bits_to_um(bits) {
        Some(um) => Ok(um),
        None => Err(StlError::OutOfBoundsCoord),
    }
}

/// Parses binary STL triangle `idx` (`3` normal `f32`s + `9` vertex `f32`s),
/// validating finiteness of all 12 `f32` fields and coordinate bounds (`±MAX_COORD_UM`).
pub fn parse_triangle_at(bytes: &[u8], idx: usize) -> Result<TriangleUm, StlError> {
    if idx >= MAX_TRIANGLES {
        return Err(StlError::TooManyTriangles);
    }
    let base = 84 + 50 * idx;
    if base + 50 > bytes.len() {
        return Err(StlError::TooShort);
    }

    let mut n_idx: usize = 0;
    while n_idx < 3 {
        let bits = match read_u32_le(bytes, base + 4 * n_idx) {
            Some(b) => b,
            None => return Err(StlError::TooShort),
        };
        if !f32_is_finite(bits) {
            return Err(StlError::NonFiniteFloat);
        }
        n_idx += 1;
    }

    let x0 = parse_coord_le(bytes, base + 12)?;
    let y0 = parse_coord_le(bytes, base + 16)?;
    let z0 = parse_coord_le(bytes, base + 20)?;
    let x1 = parse_coord_le(bytes, base + 24)?;
    let y1 = parse_coord_le(bytes, base + 28)?;
    let z1 = parse_coord_le(bytes, base + 32)?;
    let x2 = parse_coord_le(bytes, base + 36)?;
    let y2 = parse_coord_le(bytes, base + 40)?;
    let z2 = parse_coord_le(bytes, base + 44)?;

    Ok(TriangleUm {
        v0: PointUm { x: x0, y: y0, z: z0 },
        v1: PointUm { x: x1, y: y1, z: z1 },
        v2: PointUm { x: x2, y: y2, z: z2 },
    })
}

/// Parses a complete binary STL buffer into quantized `TriangleUm` records.
pub fn parse_binary_stl_triangles(bytes: &[u8]) -> Result<Vec<TriangleUm>, StlError> {
    let n = parse_binary_stl_header(bytes)?;
    let mut tris = Vec::with_capacity(n);
    let mut idx: usize = 0;
    while idx < n {
        let tri = parse_triangle_at(bytes, idx)?;
        tris.push(tri);
        idx += 1;
    }
    Ok(tris)
}

/// Snaps coordinate `c` onto the Euclidean floor grid of step `weld_um`.
pub fn snap_coord_um(c: i64, weld_um: i64) -> i64 {
    if !(MIN_WELD_UM..=MAX_WELD_UM).contains(&weld_um)
        || !(-MAX_COORD_UM..=MAX_COORD_UM).contains(&c)
    {
        return c;
    }
    c.div_euclid(weld_um) * weld_um
}

/// Snaps all three coordinates of `p` onto the `weld_um` grid.
pub fn snap_point_um(p: PointUm, weld_um: i64) -> PointUm {
    PointUm {
        x: snap_coord_um(p.x, weld_um),
        y: snap_coord_um(p.y, weld_um),
        z: snap_coord_um(p.z, weld_um),
    }
}

fn coord_in_bounds(c: i64) -> bool {
    (-MAX_COORD_UM..=MAX_COORD_UM).contains(&c)
}

fn point_in_bounds(p: PointUm) -> bool {
    coord_in_bounds(p.x) && coord_in_bounds(p.y) && coord_in_bounds(p.z)
}

/// Checks whether a triangle has distinct vertices and non-zero twice-area cross-product squared.
pub fn is_non_degenerate_tri(tri: TriangleUm) -> bool {
    if tri.v0 == tri.v1 || tri.v1 == tri.v2 || tri.v2 == tri.v0 {
        return false;
    }
    let ux = (tri.v1.x as i128) - (tri.v0.x as i128);
    let uy = (tri.v1.y as i128) - (tri.v0.y as i128);
    let uz = (tri.v1.z as i128) - (tri.v0.z as i128);
    let vx = (tri.v2.x as i128) - (tri.v0.x as i128);
    let vy = (tri.v2.y as i128) - (tri.v0.y as i128);
    let vz = (tri.v2.z as i128) - (tri.v0.z as i128);
    let cx = uy.saturating_mul(vz).saturating_sub(uz.saturating_mul(vy));
    let cy = uz.saturating_mul(vx).saturating_sub(ux.saturating_mul(vz));
    let cz = ux.saturating_mul(vy).saturating_sub(uy.saturating_mul(vx));
    let mag_sq = cx
        .saturating_mul(cx)
        .saturating_add(cy.saturating_mul(cy))
        .saturating_add(cz.saturating_mul(cz));
    mag_sq > 0
}

fn point_lt(a: PointUm, b: PointUm) -> bool {
    if a.x != b.x {
        return a.x < b.x;
    }
    if a.y != b.y {
        return a.y < b.y;
    }
    a.z < b.z
}

fn point_le(a: PointUm, b: PointUm) -> bool {
    a == b || point_lt(a, b)
}

fn make_canon_edge(a: PointUm, b: PointUm) -> CanonEdge {
    if point_lt(a, b) {
        CanonEdge { u: a, v: b, fwd: true }
    } else {
        CanonEdge { u: b, v: a, fwd: false }
    }
}

fn canon_edge_le(a: CanonEdge, b: CanonEdge) -> bool {
    if a.u != b.u {
        return point_lt(a.u, b.u);
    }
    if a.v != b.v {
        return point_lt(a.v, b.v);
    }
    !a.fwd || b.fwd
}

fn sort_points(pts: &mut [PointUm]) {
    let n = pts.len();
    if n <= 1 {
        return;
    }
    let mut scratch = Vec::with_capacity(n);
    let mut idx: usize = 0;
    while idx < n {
        scratch.push(pts[idx]);
        idx += 1;
    }
    let mut width: usize = 1;
    while width < n {
        let mut left: usize = 0;
        while left < n {
            let rem = n - left;
            let mid = if width < rem { left + width } else { n };
            let right = if width < n - mid { mid + width } else { n };
            let mut i = left;
            let mut j = mid;
            let mut k = left;
            while k < right {
                if i < mid && (j >= right || point_le(pts[i], pts[j])) {
                    scratch[k] = pts[i];
                    i += 1;
                } else {
                    scratch[k] = pts[j];
                    j += 1;
                }
                k += 1;
            }
            left = right;
        }
        let mut c: usize = 0;
        while c < n {
            pts[c] = scratch[c];
            c += 1;
        }
        width = if width <= n - width { width * 2 } else { n };
    }
}

fn sort_edges(edges: &mut [CanonEdge]) {
    let n = edges.len();
    if n <= 1 {
        return;
    }
    let mut scratch = Vec::with_capacity(n);
    let mut idx: usize = 0;
    while idx < n {
        scratch.push(edges[idx]);
        idx += 1;
    }
    let mut width: usize = 1;
    while width < n {
        let mut left: usize = 0;
        while left < n {
            let rem = n - left;
            let mid = if width < rem { left + width } else { n };
            let right = if width < n - mid { mid + width } else { n };
            let mut i = left;
            let mut j = mid;
            let mut k = left;
            while k < right {
                if i < mid && (j >= right || canon_edge_le(edges[i], edges[j])) {
                    scratch[k] = edges[i];
                    i += 1;
                } else {
                    scratch[k] = edges[j];
                    j += 1;
                }
                k += 1;
            }
            left = right;
        }
        let mut c: usize = 0;
        while c < n {
            edges[c] = scratch[c];
            c += 1;
        }
        width = if width <= n - width { width * 2 } else { n };
    }
}

fn count_unique_sorted_points(pts: &[PointUm]) -> usize {
    if pts.is_empty() {
        return 0;
    }
    let mut count: usize = 1;
    let mut idx: usize = 1;
    while idx < pts.len() {
        if pts[idx] != pts[idx - 1] {
            count += 1;
        }
        idx += 1;
    }
    count
}

/// Audits orientable 2-manifold watertightness in `O(E log E)` time using heap `Vec`
/// and iterative bottom-up merge sort (zero stack overflow, zero hash maps).
pub fn audit_manifold(tris: &[TriangleUm], weld_um: i64) -> Result<ManifoldReport, StlError> {
    if !(MIN_WELD_UM..=MAX_WELD_UM).contains(&weld_um) {
        return Err(StlError::InvalidWeldTol);
    }
    let tri_count = tris.len();
    if tri_count == 0 {
        return Err(StlError::ZeroTriangles);
    }
    if tri_count > MAX_TRIANGLES {
        return Err(StlError::TooManyTriangles);
    }

    let mut verts = Vec::with_capacity(tri_count * 3);
    let mut edges = Vec::with_capacity(tri_count * 3);
    let mut degenerate_triangles: usize = 0;

    let mut idx: usize = 0;
    while idx < tri_count {
        let raw = tris[idx];
        if !point_in_bounds(raw.v0) || !point_in_bounds(raw.v1) || !point_in_bounds(raw.v2) {
            return Err(StlError::OutOfBoundsCoord);
        }
        let v0 = snap_point_um(raw.v0, weld_um);
        let v1 = snap_point_um(raw.v1, weld_um);
        let v2 = snap_point_um(raw.v2, weld_um);
        verts.push(v0);
        verts.push(v1);
        verts.push(v2);

        let welded = TriangleUm { v0, v1, v2 };
        if !is_non_degenerate_tri(welded) {
            degenerate_triangles += 1;
        } else {
            edges.push(make_canon_edge(v0, v1));
            edges.push(make_canon_edge(v1, v2));
            edges.push(make_canon_edge(v2, v0));
        }
        idx += 1;
    }

    sort_points(&mut verts);
    let unique_vertices = count_unique_sorted_points(&verts);

    let directed_edges = edges.len();
    sort_edges(&mut edges);

    let mut open_edges: usize = 0;
    let mut non_manifold_edges: usize = 0;
    let mut e_idx: usize = 0;
    while e_idx < directed_edges {
        let cur_u = edges[e_idx].u;
        let cur_v = edges[e_idx].v;
        let mut c_fwd: usize = if edges[e_idx].fwd { 1 } else { 0 };
        let mut c_rev: usize = if edges[e_idx].fwd { 0 } else { 1 };
        e_idx += 1;
        while e_idx < directed_edges && edges[e_idx].u == cur_u && edges[e_idx].v == cur_v {
            if edges[e_idx].fwd {
                c_fwd += 1;
            } else {
                c_rev += 1;
            }
            e_idx += 1;
        }
        if c_fwd == 1 && c_rev == 1 {
            // Watertight oriented manifold edge pair.
        } else if (c_fwd == 1 && c_rev == 0) || (c_fwd == 0 && c_rev == 1) {
            open_edges += 1;
        } else {
            non_manifold_edges += 1;
        }
    }

    let is_watertight = tri_count > 0
        && open_edges == 0
        && non_manifold_edges == 0
        && degenerate_triangles == 0;

    Ok(ManifoldReport {
        triangle_count: tri_count,
        unique_vertices,
        directed_edges,
        open_edges,
        non_manifold_edges,
        degenerate_triangles,
        is_watertight,
    })
}

fn collect_unique_vertices(tris: &[TriangleUm]) -> Vec<PointUm> {
    let n = tris.len();
    let mut verts = Vec::with_capacity(n * 3);
    let mut idx: usize = 0;
    while idx < n {
        let tri = tris[idx];
        verts.push(tri.v0);
        verts.push(tri.v1);
        verts.push(tri.v2);
        idx += 1;
    }
    sort_points(&mut verts);
    let mut unique = Vec::with_capacity(verts.len());
    let mut u_idx: usize = 0;
    while u_idx < verts.len() {
        if u_idx == 0 || verts[u_idx] != verts[u_idx - 1] {
            unique.push(verts[u_idx]);
        }
        u_idx += 1;
    }
    unique
}

fn axis_coord(p: PointUm, axis: Axis) -> i64 {
    match axis {
        Axis::X => p.x,
        Axis::Y => p.y,
        Axis::Z => p.z,
    }
}

fn plane_ortho_coords(p: PointUm, axis: Axis) -> (i64, i64) {
    match axis {
        Axis::X => (p.y, p.z),
        Axis::Y => (p.x, p.z),
        Axis::Z => (p.x, p.y),
    }
}

/// Evaluates planar mating-zone flatness (`|coord - target_um| <= capture_band_um`),
/// returning `(passed, matched_vertices, worst_drift_um)` with zero float arithmetic.
pub fn eval_plane_zone(tris: &[TriangleUm], spec: PlaneZoneSpec) -> (bool, usize, u64) {
    if tris.is_empty() || tris.len() > MAX_TRIANGLES {
        return (false, 0, 0);
    }
    let unique = collect_unique_vertices(tris);
    let band: u128 = spec.capture_band_um as u128;
    let mut matched: usize = 0;
    let mut worst_drift: u128 = 0;

    let mut idx: usize = 0;
    while idx < unique.len() {
        let coord = axis_coord(unique[idx], spec.axis);
        let diff = (coord as i128).abs_diff(spec.target_um as i128);
        if diff <= band {
            matched += 1;
            if diff > worst_drift {
                worst_drift = diff;
            }
        }
        idx += 1;
    }

    let worst_u64: u64 = if worst_drift > u64::MAX as u128 {
        u64::MAX
    } else {
        worst_drift as u64
    };
    let passed = matched >= spec.min_vertices && worst_drift <= spec.max_drift_um as u128;
    (passed, matched, worst_u64)
}

/// Evaluates cylindrical bore/boss radial mating zone using pure-integer squared distances
/// (no `f64`, no `sqrt`, underflow-proof `r_nom > 0 && radial_band_um <= r_nom && max_radial_drift_um <= r_nom`),
/// returning `(passed, matched_vertices, max_sq_dev_um2)`.
pub fn eval_cylinder_bore_zone(tris: &[TriangleUm], spec: CylinderBoreSpec) -> (bool, usize, u64) {
    let r_nom: u64 = spec.nominal_dia_um / 2;
    if r_nom == 0
        || spec.radial_band_um > r_nom
        || spec.max_radial_drift_um > r_nom
        || tris.is_empty()
        || tris.len() > MAX_TRIANGLES
    {
        return (false, 0, 0);
    }

    let unique = collect_unique_vertices(tris);
    let band_lo: u128 = (r_nom - spec.radial_band_um) as u128;
    let band_hi: u128 = (r_nom as u128) + (spec.radial_band_um as u128);
    let band_lo_sq: u128 = band_lo * band_lo;
    let band_hi_sq: u128 = band_hi * band_hi;

    let drift_lo: u128 = (r_nom - spec.max_radial_drift_um) as u128;
    let drift_hi: u128 = (r_nom as u128) + (spec.max_radial_drift_um as u128);
    let drift_lo_sq: u128 = drift_lo * drift_lo;
    let drift_hi_sq: u128 = drift_hi * drift_hi;
    let r_nom_sq: u128 = (r_nom as u128) * (r_nom as u128);

    let mut matched: usize = 0;
    let mut all_within_drift: bool = true;
    let mut max_sq_dev: u128 = 0;

    let mut idx: usize = 0;
    while idx < unique.len() {
        let (u, w) = plane_ortho_coords(unique[idx], spec.axis);
        let du: u128 = (u as i128).abs_diff(spec.c0_um as i128);
        let dw: u128 = (w as i128).abs_diff(spec.c1_um as i128);
        let d_sq: u128 = du.saturating_mul(du).saturating_add(dw.saturating_mul(dw));
        if d_sq >= band_lo_sq && d_sq <= band_hi_sq {
            matched += 1;
            if d_sq < drift_lo_sq || d_sq > drift_hi_sq {
                all_within_drift = false;
            }
            let sq_dev = d_sq.abs_diff(r_nom_sq);
            if sq_dev > max_sq_dev {
                max_sq_dev = sq_dev;
            }
        }
        idx += 1;
    }

    let dev_u64: u64 = if max_sq_dev > u64::MAX as u128 {
        u64::MAX
    } else {
        max_sq_dev as u64
    };
    let passed = matched >= spec.min_vertices && all_within_drift;
    (passed, matched, dev_u64)
}
