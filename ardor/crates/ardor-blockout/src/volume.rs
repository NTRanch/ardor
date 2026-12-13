//! The convex volume: a closed convex polyhedron.
//!
//! A volume is the intersection of the half-spaces of its face planes
//! (unit outward normals; interior is `normal · p <= d`). This is the
//! studied Cyclops model with one change of convention: Cyclops stores
//! interior-pointing normals, this crate stores outward normals, which is
//! the convention the rest of the estate's geometry uses. All booleans
//! reduce to sequential half-space splitting against the other volume's
//! face planes, exactly as in the studied design.
//!
//! Volumes are stored in a canonical form — vertices sorted, face loops
//! rotated to start at their smallest vertex index, faces sorted — so two
//! volumes built by the same operations from the same inputs are equal
//! bit for bit, and serialisation is byte-stable.

use crate::error::{Error, Result};
use crate::vec3::{Plane, Vec3, cmp_f64, cmp_vec3};
use std::collections::BTreeMap;

/// Absolute tolerance for plane distance tests, in world units.
pub const EPS_PLANE: f64 = 1e-9;
/// Absolute tolerance for point coincidence tests, in world units.
pub const EPS_POINT: f64 = 1e-9;
/// Smallest volume a block may have; anything at or below is degenerate.
pub const MIN_VOLUME: f64 = 1e-12;

/// Maximum vertices in one block's volume.
pub const MAX_VERTICES_PER_BLOCK: usize = 512;
/// Maximum faces in one block's volume.
pub const MAX_FACES_PER_BLOCK: usize = 512;
/// Maximum vertices in one face loop.
pub const MAX_FACE_VERTICES: usize = 64;
/// Maximum faces on either operand of a boolean command.
pub const MAX_BOOLEAN_OPERAND_FACES: usize = 128;

/// One planar face of a volume: its plane, its ordered vertex loop
/// (counter-clockwise seen from outside), and a material index
/// (-1 = no material, matching the studied convention).
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    /// The face plane (unit outward normal).
    pub plane: Plane,
    /// Vertex indices, ordered counter-clockwise seen from outside.
    pub verts: Vec<u32>,
    /// Material index, or -1 for none.
    pub material: i32,
}

/// A closed convex polyhedron in canonical form.
#[derive(Clone, Debug, PartialEq)]
pub struct ConvexVolume {
    /// Vertex points, sorted lexicographically.
    pub vertices: Vec<Vec3>,
    /// Faces, sorted by plane then loop.
    pub faces: Vec<Face>,
}

/// True when two planes describe the same half-space within tolerance.
fn undirected_key(a: usize, b: usize) -> (usize, usize) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Remove vertices lying on the segment between their neighbours
/// (zero turn, same direction), repeating until stable. A hull point
/// set can carry such points - the union of two boxes includes the
/// shared corners mid-edge - and dropping them makes a merged face
/// the minimal polygon, matching the closed-form constructors.
fn drop_collinear(pts: &[Vec3], mut v: Vec<u32>) -> Vec<u32> {
    loop {
        if v.len() < 3 {
            return v;
        }
        let n = v.len();
        let mut dropped = false;
        for i in 0..n {
            let prev = pts[v[(i + n - 1) % n] as usize];
            let cur = pts[v[i] as usize];
            let next = pts[v[(i + 1) % n] as usize];
            let turn = (cur - prev).cross(next - cur);
            if turn.length() <= EPS_POINT && (cur - prev).dot(next - cur) > 0.0 {
                v.remove(i);
                dropped = true;
                break;
            }
        }
        if !dropped {
            return v;
        }
    }
}

fn plane_approx_eq(a: Plane, b: Plane) -> bool {
    a.normal.dot(b.normal) > 1.0 - 1e-12 && (a.d - b.d).abs() <= EPS_PLANE
}

/// Intersection point of three planes, or None when they are (near-)
/// parallel. Solves `[n1; n2; n3] p = [d1; d2; d3]` by Cramer's rule.
fn intersect3(p1: Plane, p2: Plane, p3: Plane) -> Option<Vec3> {
    let det = p1.normal.dot(p2.normal.cross(p3.normal));
    if det.abs() < 1e-12 {
        return None;
    }
    let p = (p2.normal.cross(p3.normal) * p1.d
        + p3.normal.cross(p1.normal) * p2.d
        + p1.normal.cross(p2.normal) * p3.d)
        / det;
    Some(p)
}

/// The plane of a polygon loop, from Newell's method (cross-sum form).
/// Returns None for a degenerate (zero-area) loop.
pub fn loop_plane(points: &[Vec3]) -> Option<Plane> {
    if points.len() < 3 {
        return None;
    }
    let mut n = Vec3::ZERO;
    for i in 0..points.len() {
        n = n + points[i].cross(points[(i + 1) % points.len()]);
    }
    if n.length() <= EPS_POINT {
        return None;
    }
    Some(Plane::from_normal_point(n, points[0]))
}

impl ConvexVolume {
    /// Put the volume into canonical form: collapse `-0.0`, sort vertices
    /// and remap face indices, rotate each face loop to start at its
    /// smallest vertex index, sort faces.
    fn canonicalize(&mut self) {
        for v in &mut self.vertices {
            *v = v.canonicalized();
        }
        let mut order: Vec<usize> = (0..self.vertices.len()).collect();
        order.sort_by(|&a, &b| cmp_vec3(self.vertices[a], self.vertices[b]));
        let mut remap = vec![0u32; self.vertices.len()];
        let mut sorted = Vec::with_capacity(self.vertices.len());
        for (new_idx, &old_idx) in order.iter().enumerate() {
            remap[old_idx] = new_idx as u32;
            sorted.push(self.vertices[old_idx]);
        }
        self.vertices = sorted;
        for f in &mut self.faces {
            f.plane = f.plane.canonicalized();
            for v in &mut f.verts {
                *v = remap[*v as usize];
            }
            if let Some((min_pos, _)) = f.verts.iter().enumerate().min_by_key(|pair| pair.1) {
                f.verts.rotate_left(min_pos);
            }
        }
        self.faces.sort_by(|a, b| {
            cmp_vec3(a.plane.normal, b.plane.normal)
                .then_with(|| cmp_f64(a.plane.d, b.plane.d))
                .then_with(|| a.verts.cmp(&b.verts))
        });
    }

    /// An axis-aligned box from its minimum and maximum corners.
    pub fn from_box(min: Vec3, max: Vec3) -> Result<ConvexVolume> {
        if !min.is_finite() || !max.is_finite() {
            return Err(Error::InvalidVolume {
                detail: "box corners must be finite".into(),
            });
        }
        if max.x - min.x <= EPS_POINT || max.y - min.y <= EPS_POINT || max.z - min.z <= EPS_POINT {
            return Err(Error::InvalidVolume {
                detail: "box extent must exceed EPS_POINT on every axis".into(),
            });
        }
        // Corner index bit code: bit0 = max.x side, bit1 = max.y, bit2 = max.z.
        let corner = |i: usize| {
            Vec3::new(
                if i & 1 == 0 { min.x } else { max.x },
                if i & 2 == 0 { min.y } else { max.y },
                if i & 4 == 0 { min.z } else { max.z },
            )
        };
        let vertices: Vec<Vec3> = (0..8).map(corner).collect();
        let face = |normal: Vec3, d: f64, verts: &[u32]| Face {
            plane: Plane { normal, d },
            verts: verts.to_vec(),
            material: -1,
        };
        let faces = vec![
            face(Vec3::new(0.0, -1.0, 0.0), -min.y, &[0, 1, 5, 4]),
            face(Vec3::new(0.0, 1.0, 0.0), max.y, &[2, 6, 7, 3]),
            face(Vec3::new(0.0, 0.0, -1.0), -min.z, &[0, 2, 3, 1]),
            face(Vec3::new(0.0, 0.0, 1.0), max.z, &[4, 5, 7, 6]),
            face(Vec3::new(-1.0, 0.0, 0.0), -min.x, &[0, 4, 6, 2]),
            face(Vec3::new(1.0, 0.0, 0.0), max.x, &[1, 3, 7, 5]),
        ];
        let mut vol = ConvexVolume { vertices, faces };
        vol.canonicalize();
        vol.validate()?;
        Ok(vol)
    }

    /// A prism: a convex planar base polygon extruded along a vector.
    /// The base must be planar and convex; a non-convex or non-planar base
    /// is refused, never silently hulled.
    pub fn from_prism(base: &[Vec3], extrude: Vec3) -> Result<ConvexVolume> {
        if base.len() < 3 || base.len() > MAX_FACE_VERTICES {
            return Err(Error::InvalidVolume {
                detail: format!("prism base must have 3..={MAX_FACE_VERTICES} points"),
            });
        }
        if extrude.length() <= EPS_POINT {
            return Err(Error::DegenerateHull {
                detail: "prism extrusion is zero-length".into(),
            });
        }
        let base_plane = loop_plane(base).ok_or_else(|| Error::DegenerateHull {
            detail: "prism base has zero area".into(),
        })?;
        for p in base {
            if base_plane.signed_distance(*p).abs() > EPS_PLANE {
                return Err(Error::InvalidVolume {
                    detail: "prism base is not planar".into(),
                });
            }
        }
        // Base convexity in the base plane's own 2D frame.
        let n = base_plane.normal;
        let axis = if n.x.abs() <= n.y.abs() && n.x.abs() <= n.z.abs() {
            Vec3::new(1.0, 0.0, 0.0)
        } else if n.y.abs() <= n.z.abs() {
            Vec3::new(0.0, 1.0, 0.0)
        } else {
            Vec3::new(0.0, 0.0, 1.0)
        };
        let u = n.cross(axis).normalized();
        let v = n.cross(u);
        let turns: Vec<f64> = (0..base.len())
            .map(|i| {
                let a = base[i];
                let b = base[(i + 1) % base.len()];
                let c = base[(i + 2) % base.len()];
                let e1 = b - a;
                let e2 = c - b;
                e1.dot(u) * e2.dot(v) - e1.dot(v) * e2.dot(u)
            })
            .collect();
        if turns.iter().any(|&t| t < -1e-12) && turns.iter().any(|&t| t > 1e-12) {
            return Err(Error::InvalidVolume {
                detail: "prism base is not convex".into(),
            });
        }
        let dir = extrude.normalized();
        let centroid =
            base.iter().fold(Vec3::ZERO, |acc, &p| acc + p) / base.len() as f64 + extrude * 0.5;
        let mut planes = vec![
            Plane::from_normal_point(-dir, base[0]),
            Plane::from_normal_point(dir, base[0] + extrude),
        ];
        for i in 0..base.len() {
            let a = base[i];
            let b = base[(i + 1) % base.len()];
            let mut side = (b - a).cross(extrude);
            if side.length() <= EPS_POINT {
                return Err(Error::DegenerateHull {
                    detail: "prism base edge is parallel to the extrusion".into(),
                });
            }
            side = side.normalized();
            let mut plane = Plane::from_normal_point(side, a);
            if plane.signed_distance(centroid) > 0.0 {
                plane = plane.flipped();
            }
            planes.push(plane);
        }
        ConvexVolume::from_planes(&planes, -1).ok_or(Error::EmptyResult { op: "from_prism" })
    }

    /// Build a volume from a set of half-spaces: the hull points are the
    /// triple-plane intersections that satisfy every half-space (the
    /// studied Cyclops construction), and each face's loop is those points
    /// sorted angularly around the face centroid in a deterministic plane
    /// basis. Returns None when the intersection is empty or degenerate.
    pub fn from_planes(planes_in: &[Plane], material: i32) -> Option<ConvexVolume> {
        let mut planes: Vec<Plane> = Vec::new();
        for p in planes_in {
            if !p.normal.is_finite() || !p.d.is_finite() {
                return None;
            }
            if !planes.iter().any(|&q| plane_approx_eq(q, *p)) {
                planes.push(*p);
            }
        }
        let mut points: Vec<Vec3> = Vec::new();
        for i in 0..planes.len() {
            for j in i + 1..planes.len() {
                for k in j + 1..planes.len() {
                    if let Some(p) = intersect3(planes[i], planes[j], planes[k]) {
                        if !p.is_finite() {
                            continue;
                        }
                        if planes.iter().all(|q| q.signed_distance(p) <= EPS_PLANE)
                            && !points.iter().any(|&q| (q - p).length() <= EPS_POINT)
                        {
                            points.push(p);
                        }
                    }
                }
            }
        }
        if points.len() < 4 {
            return None;
        }
        let mut faces: Vec<Face> = Vec::new();
        for pl in &planes {
            let mut on: Vec<Vec3> = points
                .iter()
                .copied()
                .filter(|&p| pl.signed_distance(p).abs() <= EPS_PLANE)
                .collect();
            if on.len() < 3 {
                continue;
            }
            let centroid = on.iter().fold(Vec3::ZERO, |acc, &p| acc + p) / on.len() as f64;
            let n = pl.normal;
            let axis = if n.x.abs() <= n.y.abs() && n.x.abs() <= n.z.abs() {
                Vec3::new(1.0, 0.0, 0.0)
            } else if n.y.abs() <= n.z.abs() {
                Vec3::new(0.0, 1.0, 0.0)
            } else {
                Vec3::new(0.0, 0.0, 1.0)
            };
            let u = n.cross(axis).normalized();
            let v = n.cross(u);
            on.sort_by(|&a, &b| {
                let pa = a - centroid;
                let pb = b - centroid;
                cmp_f64(pa.dot(v).atan2(pa.dot(u)), pb.dot(v).atan2(pb.dot(u)))
                    .then_with(|| cmp_f64(pa.length_squared(), pb.length_squared()))
                    .then_with(|| cmp_vec3(a, b))
            });
            let verts: Vec<u32> = on
                .iter()
                .map(|p| {
                    points
                        .iter()
                        .position(|q| q == p)
                        .expect("on-plane point is a hull point") as u32
                })
                .collect();
            faces.push(Face {
                plane: *pl,
                verts,
                material,
            });
        }
        if faces.len() < 4 {
            return None;
        }
        let mut vol = ConvexVolume {
            vertices: points,
            faces,
        };
        vol.canonicalize();
        if vol.volume() <= MIN_VOLUME {
            return None;
        }
        Some(vol)
    }

    /// The convex hull of a point set, as a volume. Faces are built by an
    /// incremental beneath-beyond hull and coplanar triangles are merged
    /// into polygon faces. Face materials are adopted from `sources` by
    /// plane matching (first match wins; unmatched faces get -1).
    /// Refuses degenerate point sets (too few, collinear, coplanar).
    pub fn hull_of(points: &[Vec3], sources: &[&ConvexVolume]) -> Result<ConvexVolume> {
        // Deterministic input: sort, drop exact duplicates.
        let mut pts: Vec<Vec3> = points.to_vec();
        for p in &mut pts {
            if !p.is_finite() {
                return Err(Error::InvalidVolume {
                    detail: "hull point is not finite".into(),
                });
            }
            *p = p.canonicalized();
        }
        pts.sort_by(|&a, &b| cmp_vec3(a, b));
        pts.dedup();
        if pts.len() < 4 {
            return Err(Error::DegenerateHull {
                detail: "fewer than 4 distinct points".into(),
            });
        }
        if pts.len() > MAX_VERTICES_PER_BLOCK {
            return Err(Error::LimitExceeded {
                what: "vertices per block",
                limit: MAX_VERTICES_PER_BLOCK,
                actual: pts.len(),
            });
        }
        // Initial tetrahedron: farthest-point chain.
        let a = pts[0];
        let b = pts
            .iter()
            .copied()
            .max_by(|&x, &y| cmp_f64((x - a).length_squared(), (y - a).length_squared()))
            .expect("non-empty");
        let ab = b - a;
        let dist_to_line = |p: Vec3| {
            let ap = p - a;
            (ap - ab * (ap.dot(ab) / ab.length_squared())).length_squared()
        };
        let c = pts
            .iter()
            .copied()
            .max_by(|&x, &y| cmp_f64(dist_to_line(x), dist_to_line(y)))
            .expect("non-empty");
        if dist_to_line(c) <= EPS_POINT * EPS_POINT {
            return Err(Error::DegenerateHull {
                detail: "all points are collinear".into(),
            });
        }
        let abc = loop_plane(&[a, b, c]).expect("non-collinear triple has a plane");
        let d = pts
            .iter()
            .copied()
            .max_by(|&x, &y| cmp_f64(abc.signed_distance(x).abs(), abc.signed_distance(y).abs()))
            .expect("non-empty");
        if abc.signed_distance(d).abs() <= EPS_PLANE {
            return Err(Error::DegenerateHull {
                detail: "all points are coplanar".into(),
            });
        }
        let idx = |p: Vec3| {
            pts.iter()
                .position(|&q| q == p)
                .expect("tetra point is in the set")
        };
        let (ia, ib, ic, id) = (idx(a), idx(b), idx(c), idx(d));
        let interior = (a + b + c + d) * 0.25;
        // Triangles as index triples, wound counter-clockwise from outside.
        let mut tris: Vec<[usize; 3]> = Vec::new();
        for (x, y, z, opp) in [
            (ia, ib, ic, id),
            (ia, id, ib, ic),
            (ia, ic, id, ib),
            (ib, id, ic, ia),
        ] {
            let mut t = [x, y, z];
            let pl = loop_plane(&[pts[x], pts[y], pts[z]]).expect("tetra face has a plane");
            if pl.signed_distance(pts[opp]) > 0.0 {
                t.swap(1, 2);
            }
            tris.push(t);
        }
        let tri_plane = |t: &[usize; 3]| {
            loop_plane(&[pts[t[0]], pts[t[1]], pts[t[2]]]).expect("tri has a plane")
        };
        // Beneath-beyond: add each remaining point that lies outside.
        let seeds = [ia, ib, ic, id];
        for (pi, &p) in pts.iter().enumerate() {
            if seeds.contains(&pi) {
                continue;
            }
            let visible: Vec<bool> = tris
                .iter()
                .map(|t| tri_plane(t).signed_distance(p) > EPS_PLANE)
                .collect();
            if !visible.iter().any(|&v| v) {
                continue;
            }
            // Horizon edges: directed edges of visible triangles whose
            // reverse edge belongs to a non-visible triangle.
            let has_directed = |from: usize, to: usize, want_visible: bool| {
                tris.iter().zip(visible.iter()).any(|(t, vis)| {
                    *vis == want_visible && (0..3).any(|e| t[e] == from && t[(e + 1) % 3] == to)
                })
            };
            let mut horizon: Vec<(usize, usize)> = Vec::new();
            for (ti, t) in tris.iter().enumerate() {
                if !visible[ti] {
                    continue;
                }
                for e in 0..3 {
                    let (from, to) = (t[e], t[(e + 1) % 3]);
                    if (!has_directed(to, from, true) || has_directed(to, from, false))
                        && !horizon.contains(&(from, to))
                    {
                        horizon.push((from, to));
                    }
                }
            }
            let mut next: Vec<[usize; 3]> = tris
                .iter()
                .zip(visible.iter())
                .filter(|(_, vis)| !**vis)
                .map(|(t, _)| *t)
                .collect();
            for (from, to) in horizon {
                let mut t = [from, to, pi];
                let pl = tri_plane(&t);
                if pl.signed_distance(interior) > 0.0 {
                    t.swap(0, 1);
                }
                next.push(t);
            }
            tris = next;
        }
        // Merge coplanar triangles into polygon faces.
        let mut keyed: Vec<(Plane, [usize; 3])> = tris.iter().map(|t| (tri_plane(t), *t)).collect();
        keyed.sort_by(|x, y| {
            cmp_vec3(x.0.normal, y.0.normal)
                .then_with(|| cmp_f64(x.0.d, y.0.d))
                .then_with(|| x.1.cmp(&y.1))
        });
        let mut faces: Vec<Face> = Vec::new();
        let mut gi = 0;
        while gi < keyed.len() {
            let plane = keyed[gi].0;
            let mut group: Vec<[usize; 3]> = vec![keyed[gi].1];
            let mut gj = gi + 1;
            while gj < keyed.len() && plane_approx_eq(keyed[gj].0, plane) {
                group.push(keyed[gj].1);
                gj += 1;
            }
            gi = gj;
            // Boundary edges: directed edges whose undirected pair
            // occurs exactly once across the group. A shared edge
            // appears once in each direction, so keying the counts by
            // the directed pair would keep both directions as
            // boundary and the chain below could never form.
            let mut counts: BTreeMap<(usize, usize), usize> = BTreeMap::new();
            for t in &group {
                for e in 0..3 {
                    let (a, b) = (t[e], t[(e + 1) % 3]);
                    *counts.entry(undirected_key(a, b)).or_default() += 1;
                }
            }
            let mut boundary: Vec<(usize, usize)> = Vec::new();
            for t in &group {
                for e in 0..3 {
                    let (a, b) = (t[e], t[(e + 1) % 3]);
                    if counts.get(&undirected_key(a, b)) == Some(&1) {
                        boundary.push((a, b));
                    }
                }
            }
            let mut follow: BTreeMap<usize, usize> = BTreeMap::new();
            let mut chained = boundary.len() >= 3;
            for &(from, to) in &boundary {
                if follow.insert(from, to).is_some() {
                    chained = false;
                }
            }
            let mut loop_verts: Vec<u32> = Vec::new();
            if chained {
                let start = *follow.keys().min().expect("boundary is non-empty");
                let mut cur = start;
                loop {
                    loop_verts.push(cur as u32);
                    match follow.get(&cur) {
                        Some(&nxt) => {
                            cur = nxt;
                            if cur == start {
                                break;
                            }
                            if loop_verts.len() > boundary.len() {
                                chained = false;
                                break;
                            }
                        }
                        None => {
                            chained = false;
                            break;
                        }
                    }
                }
                if loop_verts.len() != boundary.len() {
                    chained = false;
                }
            }
            if chained {
                let loop_verts = drop_collinear(&pts, loop_verts);
                if loop_verts.len() >= 3 {
                    faces.push(Face {
                        plane,
                        verts: loop_verts,
                        material: -1,
                    });
                } else {
                    chained = false;
                }
            }
            if !chained {
                // Fallback: keep the group's triangles as separate faces.
                for t in &group {
                    faces.push(Face {
                        plane,
                        verts: vec![t[0] as u32, t[1] as u32, t[2] as u32],
                        material: -1,
                    });
                }
            }
        }
        // Drop points no face references.
        let mut used = vec![false; pts.len()];
        for f in &faces {
            for &v in &f.verts {
                used[v as usize] = true;
            }
        }
        let mut remap = vec![0u32; pts.len()];
        let mut vertices: Vec<Vec3> = Vec::new();
        for (i, &p) in pts.iter().enumerate() {
            if used[i] {
                remap[i] = vertices.len() as u32;
                vertices.push(p);
            }
        }
        for f in &mut faces {
            for v in &mut f.verts {
                *v = remap[*v as usize];
            }
        }
        let mut vol = ConvexVolume { vertices, faces };
        vol.adopt_materials(sources, None);
        vol.canonicalize();
        vol.validate()?;
        Ok(vol)
    }

    /// Copy face materials from source volumes by plane matching. When
    /// `cut` is given, a face lying on the cut plane takes the cut material.
    fn adopt_materials(&mut self, sources: &[&ConvexVolume], cut: Option<(Plane, i32)>) {
        for f in &mut self.faces {
            if let Some((cp, m)) = cut
                && plane_approx_eq(f.plane, cp)
            {
                f.material = m;
                continue;
            }
            for src in sources {
                if let Some(sf) = src
                    .faces
                    .iter()
                    .find(|sf| plane_approx_eq(sf.plane, f.plane))
                {
                    f.material = sf.material;
                    break;
                }
            }
        }
    }

    /// Intersect this volume with one more half-space. The new face (if
    /// any) takes `cut_material`; other faces keep their materials.
    /// Returns None when nothing (or only a degenerate sliver) remains.
    pub fn cut(&self, plane: Plane, cut_material: i32) -> Option<ConvexVolume> {
        let mut planes: Vec<Plane> = self.faces.iter().map(|f| f.plane).collect();
        planes.push(plane);
        let mut vol = ConvexVolume::from_planes(&planes, -1)?;
        vol.adopt_materials(&[self], Some((plane, cut_material)));
        Some(vol)
    }

    /// Subtract `other` from this volume: returns the disjoint convex
    /// fragments of `self \ other`, in the order they are split off by
    /// `other`'s canonical face order. Faces created against a tool face
    /// take that tool face's material. An empty result means `other`
    /// covers this volume entirely.
    pub fn subtract(&self, other: &ConvexVolume) -> Vec<ConvexVolume> {
        let mut result: Vec<ConvexVolume> = Vec::new();
        let mut running = self.clone();
        for f in &other.faces {
            // Cheap exact pre-test on vertices: if the running volume is
            // entirely inside this half-space the fragment is empty and
            // the cut is a no-op; if entirely outside, the fragment is the
            // whole running volume and nothing remains.
            let dists: Vec<f64> = running
                .vertices
                .iter()
                .map(|&p| f.plane.signed_distance(p))
                .collect();
            if dists.iter().all(|&d| d <= EPS_PLANE) {
                continue;
            }
            if dists.iter().all(|&d| d >= -EPS_PLANE) {
                result.push(running.clone());
                return result;
            }
            if let Some(frag) = running.cut(f.plane.flipped(), f.material) {
                result.push(frag);
            }
            match running.cut(f.plane, f.material) {
                Some(r) => running = r,
                None => return result,
            }
        }
        result
    }

    /// Intersect two volumes. Faces keep the material of whichever source
    /// they came from (this volume first). None when disjoint.
    pub fn intersect(&self, other: &ConvexVolume) -> Option<ConvexVolume> {
        let mut planes: Vec<Plane> = self.faces.iter().map(|f| f.plane).collect();
        planes.extend(other.faces.iter().map(|f| f.plane));
        let mut vol = ConvexVolume::from_planes(&planes, -1)?;
        vol.adopt_materials(&[self, other], None);
        Some(vol)
    }

    /// The volume translated by an offset.
    pub fn translated(&self, offset: Vec3) -> ConvexVolume {
        let mut vol = self.clone();
        for p in &mut vol.vertices {
            *p = *p + offset;
        }
        for f in &mut vol.faces {
            f.plane.d += f.plane.normal.dot(offset);
        }
        vol.canonicalize();
        vol
    }

    /// The volume's face planes.
    pub fn planes(&self) -> Vec<Plane> {
        self.faces.iter().map(|f| f.plane).collect()
    }

    /// True when the point is inside or on the volume (within EPS_PLANE).
    pub fn contains_point(&self, p: Vec3) -> bool {
        self.faces
            .iter()
            .all(|f| f.plane.signed_distance(p) <= EPS_PLANE)
    }

    /// Signed volume by the divergence theorem over fan-triangulated
    /// faces. Positive for a correctly wound volume.
    pub fn volume(&self) -> f64 {
        let mut total = 0.0;
        for f in &self.faces {
            let a = self.vertices[f.verts[0] as usize];
            for w in f.verts.windows(2).skip(1) {
                let b = self.vertices[w[0] as usize];
                let c = self.vertices[w[1] as usize];
                total += a.dot(b.cross(c));
            }
        }
        total / 6.0
    }

    /// Total surface area.
    pub fn surface_area(&self) -> f64 {
        let mut total = 0.0;
        for f in &self.faces {
            let a = self.vertices[f.verts[0] as usize];
            for w in f.verts.windows(2).skip(1) {
                let b = self.vertices[w[0] as usize];
                let c = self.vertices[w[1] as usize];
                total += (b - a).cross(c - a).length() * 0.5;
            }
        }
        total
    }

    /// Volume-weighted centroid.
    pub fn centroid(&self) -> Vec3 {
        let mut weighted = Vec3::ZERO;
        let mut weight_sum = 0.0;
        for f in &self.faces {
            let a = self.vertices[f.verts[0] as usize];
            for w in f.verts.windows(2).skip(1) {
                let b = self.vertices[w[0] as usize];
                let c = self.vertices[w[1] as usize];
                let w = a.dot(b.cross(c));
                weight_sum += w;
                weighted = weighted + (a + b + c) * w;
            }
        }
        if weight_sum.abs() <= MIN_VOLUME {
            return Vec3::ZERO;
        }
        weighted / (4.0 * weight_sum)
    }

    /// Axis-aligned bounds as (min, max).
    pub fn aabb(&self) -> (Vec3, Vec3) {
        let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for &p in &self.vertices {
            min = Vec3::new(min.x.min(p.x), min.y.min(p.y), min.z.min(p.z));
            max = Vec3::new(max.x.max(p.x), max.y.max(p.y), max.z.max(p.z));
        }
        (min, max)
    }

    /// The derived edge set: sorted unique undirected vertex pairs.
    pub fn edges(&self) -> Vec<(u32, u32)> {
        let mut set: Vec<(u32, u32)> = Vec::new();
        for f in &self.faces {
            for i in 0..f.verts.len() {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % f.verts.len()];
                let e = if a < b { (a, b) } else { (b, a) };
                if !set.contains(&e) {
                    set.push(e);
                }
            }
        }
        set.sort();
        set
    }

    /// Validate the volume: counts within limits, finite coordinates,
    /// in-range distinct loop indices, planar faces, convex outward-wound
    /// loops, closedness (every directed edge paired with its reverse),
    /// half-space convexity, and positive volume. Any failure is a named
    /// refusal; nothing is repaired.
    pub fn validate(&self) -> Result<()> {
        let bad = |detail: &str| Error::InvalidVolume {
            detail: detail.to_string(),
        };
        if self.vertices.len() < 4 {
            return Err(bad("fewer than 4 vertices"));
        }
        if self.vertices.len() > MAX_VERTICES_PER_BLOCK {
            return Err(Error::LimitExceeded {
                what: "vertices per block",
                limit: MAX_VERTICES_PER_BLOCK,
                actual: self.vertices.len(),
            });
        }
        if self.faces.len() < 4 {
            return Err(bad("fewer than 4 faces"));
        }
        if self.faces.len() > MAX_FACES_PER_BLOCK {
            return Err(Error::LimitExceeded {
                what: "faces per block",
                limit: MAX_FACES_PER_BLOCK,
                actual: self.faces.len(),
            });
        }
        for (i, p) in self.vertices.iter().enumerate() {
            if !p.is_finite() {
                return Err(bad(&format!("vertex {i} is not finite")));
            }
        }
        let mut directed: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            if f.verts.len() < 3 {
                return Err(bad(&format!("face {fi} has fewer than 3 vertices")));
            }
            if f.verts.len() > MAX_FACE_VERTICES {
                return Err(Error::LimitExceeded {
                    what: "vertices per face",
                    limit: MAX_FACE_VERTICES,
                    actual: f.verts.len(),
                });
            }
            let mut seen = f.verts.clone();
            seen.sort_unstable();
            if seen.windows(2).any(|w| w[0] == w[1]) {
                return Err(bad(&format!("face {fi} repeats a vertex")));
            }
            if (f.plane.normal.length() - 1.0).abs() > 1e-6 || !f.plane.normal.is_finite() {
                return Err(bad(&format!("face {fi} plane normal is not unit")));
            }
            for &vi in &f.verts {
                if vi as usize >= self.vertices.len() {
                    return Err(bad(&format!("face {fi} vertex index {vi} out of range")));
                }
                let p = self.vertices[vi as usize];
                if f.plane.signed_distance(p).abs() > EPS_PLANE {
                    return Err(bad(&format!("face {fi} is not planar")));
                }
            }
            // Loop convexity and outward winding: consecutive edge turns
            // must all agree with the outward normal.
            let n = f.verts.len();
            for i in 0..n {
                let prev = self.vertices[f.verts[i] as usize];
                let cur = self.vertices[f.verts[(i + 1) % n] as usize];
                let next = self.vertices[f.verts[(i + 2) % n] as usize];
                let turn = (cur - prev).cross(next - cur);
                if turn.dot(f.plane.normal) < -1e-9 * (1.0 + turn.length()) {
                    return Err(bad(&format!(
                        "face {fi} loop is not convex or is wound inward"
                    )));
                }
            }
            for i in 0..n {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % n];
                *directed.entry((a, b)).or_default() += 1;
            }
        }
        for (&(a, b), &count) in &directed {
            if count != 1 || directed.get(&(b, a)) != Some(&1) {
                return Err(bad(&format!(
                    "edge {a}-{b} is not shared by exactly two faces in opposite directions"
                )));
            }
        }
        for (vi, &p) in self.vertices.iter().enumerate() {
            for (fi, f) in self.faces.iter().enumerate() {
                if f.plane.signed_distance(p) > EPS_PLANE {
                    return Err(bad(&format!(
                        "vertex {vi} lies outside face {fi}'s half-space (volume is not convex)"
                    )));
                }
            }
        }
        if self.volume() <= MIN_VOLUME {
            return Err(bad(
                "volume is zero or negative (degenerate or inward-wound)",
            ));
        }
        Ok(())
    }

    /// The volume with one face's plane moved along its outward normal
    /// by `offset` (positive expands). Other faces keep their materials;
    /// the moved face keeps its material. Returns None when the moved
    /// plane makes the volume empty or degenerate.
    pub fn face_translated(&self, face: usize, offset: f64) -> Option<ConvexVolume> {
        let mut planes = self.planes();
        let moved = planes[face];
        planes[face].d += offset;
        let mut vol = ConvexVolume::from_planes(&planes, -1)?;
        vol.adopt_materials(&[self], None);
        let target = Plane {
            normal: moved.normal,
            d: moved.d + offset,
        };
        for f in &mut vol.faces {
            if plane_approx_eq(f.plane, target) {
                f.material = self.faces[face].material;
            }
        }
        Some(vol)
    }
}
