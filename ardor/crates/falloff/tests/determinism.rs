//! Determinism: same inputs → byte-identical field, in binary and
//! text form, across repeated computations.

use falloff::format::{write_field_binary, write_field_text};
use falloff::{Curve, FalloffParams, NoiseParams, Surface, SurfacePoint, compute_field};

/// Small deterministic LCG so the fixture surface needs no RNG crate
/// and is identical on every run and host.
struct Lcg(u64);

impl Lcg {
    fn next_f32(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let bits = (self.0 >> 40) as u32;
        bits as f32 / 16_777_216.0
    }
}

fn fixture_surface() -> Surface {
    let mut lcg = Lcg(0x5eed);
    let points: Vec<SurfacePoint> = (0..256)
        .map(|_| {
            let position = [
                lcg.next_f32() * 4.0 - 2.0,
                lcg.next_f32() * 4.0 - 2.0,
                lcg.next_f32() * 4.0 - 2.0,
            ];
            // Normal = normalized position, falling back to +Z at the
            // (measure-zero) origin.
            let len =
                (position[0] * position[0] + position[1] * position[1] + position[2] * position[2])
                    .sqrt();
            let normal = if len > 0.01 {
                [position[0] / len, position[1] / len, position[2] / len]
            } else {
                [0.0, 0.0, 1.0]
            };
            SurfacePoint { position, normal }
        })
        .collect();
    Surface::new(points).unwrap()
}

fn fixture_params() -> FalloffParams {
    FalloffParams {
        anchor: [-1.544, 0.2634, 1.6389],
        width: 1.4514,
        mix_factor: 0.45833334,
        noise_offset: 0.4,
        noise: NoiseParams {
            seed: 42,
            scale: 4.0,
            detail: 4.5,
            roughness: 0.36666667,
            lacunarity: 2.0,
        },
        curve: Curve::new(vec![(0.0, 0.0), (0.14545478, 0.7875005), (1.0, 1.0)]).unwrap(),
        max_thickness: 0.04,
    }
}

#[test]
fn repeated_computation_is_byte_identical() {
    let surface = fixture_surface();
    let params = fixture_params();
    let first = compute_field(&surface, &params).unwrap();
    let second = compute_field(&surface, &params).unwrap();
    assert_eq!(write_field_binary(&first), write_field_binary(&second));
    assert_eq!(write_field_text(&first), write_field_text(&second));
    // And the field is not degenerate: the fixture must exercise a
    // real spread of coverage, or the equality above proves little.
    let min = first.iter().map(|p| p.coverage).fold(1.0f32, f32::min);
    let max = first.iter().map(|p| p.coverage).fold(0.0f32, f32::max);
    assert!(max - min > 0.25, "coverage spread too small: {min}..{max}");
}
