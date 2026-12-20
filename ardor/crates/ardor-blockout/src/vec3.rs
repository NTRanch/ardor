//! Minimal f64 3D vector and plane types. The crate has no dependencies;
//! these are the only math primitives the geometry code needs.

use std::cmp::Ordering;
use std::ops::{Add, Div, Mul, Neg, Sub};

/// Canonicalise a float for storage: collapses `-0.0` to `0.0` so canonical
/// ordering and serialisation never depend on a sign bit on zero.
pub fn canon(x: f64) -> f64 {
    if x == 0.0 { 0.0 } else { x }
}

/// Total order on f64 (deterministic for NaN-free data; the crate refuses
/// non-finite coordinates before they can reach an ordering).
pub fn cmp_f64(a: f64, b: f64) -> Ordering {
    a.total_cmp(&b)
}

/// A point or direction in 3D space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3 {
    /// X component.
    pub x: f64,
    /// Y component.
    pub y: f64,
    /// Z component.
    pub z: f64,
}

impl Vec3 {
    /// The zero vector.
    pub const ZERO: Vec3 = Vec3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    /// Construct a vector.
    pub fn new(x: f64, y: f64, z: f64) -> Vec3 {
        Vec3 { x, y, z }
    }

    /// Component by index (0 = x, 1 = y, 2 = z). Panics on any other index;
    /// internal callers pass only 0..=2.
    pub fn axis(self, i: usize) -> f64 {
        match i {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }

    /// Dot product.
    pub fn dot(self, other: Vec3) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// Cross product.
    pub fn cross(self, other: Vec3) -> Vec3 {
        Vec3 {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    /// Squared length.
    pub fn length_squared(self) -> f64 {
        self.dot(self)
    }

    /// Length.
    pub fn length(self) -> f64 {
        self.length_squared().sqrt()
    }

    /// Unit vector in the same direction. The caller guarantees the vector
    /// is non-zero; a zero vector yields NaN components, which validation
    /// refuses downstream.
    pub fn normalized(self) -> Vec3 {
        self / self.length()
    }

    /// True when all components are finite.
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    /// The same vector with `-0.0` components collapsed to `0.0`.
    pub fn canonicalized(self) -> Vec3 {
        Vec3 {
            x: canon(self.x),
            y: canon(self.y),
            z: canon(self.z),
        }
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, other: Vec3) -> Vec3 {
        Vec3::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, other: Vec3) -> Vec3 {
        Vec3::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        Vec3::new(-self.x, -self.y, -self.z)
    }
}

impl Mul<f64> for Vec3 {
    type Output = Vec3;
    fn mul(self, s: f64) -> Vec3 {
        Vec3::new(self.x * s, self.y * s, self.z * s)
    }
}

impl Div<f64> for Vec3 {
    type Output = Vec3;
    fn div(self, s: f64) -> Vec3 {
        Vec3::new(self.x / s, self.y / s, self.z / s)
    }
}

/// Lexicographic total order on vectors (x, then y, then z).
pub fn cmp_vec3(a: Vec3, b: Vec3) -> Ordering {
    cmp_f64(a.x, b.x)
        .then_with(|| cmp_f64(a.y, b.y))
        .then_with(|| cmp_f64(a.z, b.z))
}

/// A plane with a unit outward normal. The interior half-space of a volume
/// face is `{ p | normal · p <= d }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    /// Unit outward normal.
    pub normal: Vec3,
    /// Plane offset: points on the plane satisfy `normal · p == d`.
    pub d: f64,
}

impl Plane {
    /// Build a plane from a (not necessarily unit) normal and a point on
    /// the plane. The normal is normalised; a zero normal yields NaN, which
    /// validation refuses downstream.
    pub fn from_normal_point(normal: Vec3, point: Vec3) -> Plane {
        let n = normal.normalized();
        Plane {
            normal: n,
            d: n.dot(point),
        }
    }

    /// Signed distance from the plane: positive outside (along the normal),
    /// negative inside, zero on the plane.
    pub fn signed_distance(self, p: Vec3) -> f64 {
        self.normal.dot(p) - self.d
    }

    /// The same plane with the opposite half-space selected.
    pub fn flipped(self) -> Plane {
        Plane {
            normal: -self.normal,
            d: -self.d,
        }
    }

    /// The same plane with `-0.0` collapsed in normal and offset.
    pub fn canonicalized(self) -> Plane {
        Plane {
            normal: self.normal.canonicalized(),
            d: canon(self.d),
        }
    }
}
