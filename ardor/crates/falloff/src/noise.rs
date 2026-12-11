//! Seeded 3D value-noise fBm — the estate noise for the accumulation
//! field. Pure integer lattice hashing plus fixed-order `f32`
//! arithmetic: no transcendentals, no platform-dependent functions,
//! so a field is reproducible byte-for-byte outside Blender (whose
//! own hash noise is not seedable and not portable).

/// Hard bound on fBm octaves, however large a `detail` a caller asks
/// for (validation refuses beyond this; the loop never runs past it).
pub const DETAIL_MAX: f32 = 24.0;

/// SplitMix64-style finalizer: avalanche-mixes a 64-bit word.
fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Hash one integer lattice point and the seed to a value in [0, 1).
/// The result is built from the top 24 bits of the mixed word, so it
/// is exactly representable in `f32` and identical on every platform.
fn lattice_value(seed: u64, ix: i64, iy: i64, iz: i64) -> f32 {
    let mut h = seed ^ 0x9e37_79b9_7f4a_7c15;
    h = mix64(h ^ (ix as u64).wrapping_mul(0xa24b_aed5_963e_e407));
    h = mix64(h ^ (iy as u64).wrapping_mul(0x9fb2_1c65_1e98_df25));
    h = mix64(h ^ (iz as u64).wrapping_mul(0x51f7_5a6d_2c1b_3d49));
    let bits = (h >> 40) as u32; // 24 bits
    bits as f32 / 16_777_216.0
}

/// Quintic fade (smootherstep) for lattice interpolation.
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Single-octave value noise at `p`, output in [0, 1).
fn value_noise(seed: u64, p: [f32; 3]) -> f32 {
    let ix = p[0].floor() as i64;
    let iy = p[1].floor() as i64;
    let iz = p[2].floor() as i64;
    let fx = fade(p[0] - ix as f32);
    let fy = fade(p[1] - iy as f32);
    let fz = fade(p[2] - iz as f32);
    let c000 = lattice_value(seed, ix, iy, iz);
    let c100 = lattice_value(seed, ix + 1, iy, iz);
    let c010 = lattice_value(seed, ix, iy + 1, iz);
    let c110 = lattice_value(seed, ix + 1, iy + 1, iz);
    let c001 = lattice_value(seed, ix, iy, iz + 1);
    let c101 = lattice_value(seed, ix + 1, iy, iz + 1);
    let c011 = lattice_value(seed, ix, iy + 1, iz + 1);
    let c111 = lattice_value(seed, ix + 1, iy + 1, iz + 1);
    let x00 = lerp(c000, c100, fx);
    let x10 = lerp(c010, c110, fx);
    let x01 = lerp(c001, c101, fx);
    let x11 = lerp(c011, c111, fx);
    lerp(lerp(x00, x10, fy), lerp(x01, x11, fy), fz)
}

/// Fractal sum in the shape of Blender's Noise Texture parameters:
/// `detail` is a float octave count (the final octave is weighted by
/// its fractional part, as in Blender), `roughness` is the per-octave
/// amplitude persistence, `lacunarity` the per-octave frequency gain.
/// Output is amplitude-normalized to [0, 1].
///
/// Callers validate: `detail` in [0, DETAIL_MAX], `roughness` in
/// [0, 1], `lacunarity` > 0, all finite. The octave loop is bounded
/// by DETAIL_MAX regardless.
pub fn fbm(seed: u64, p: [f32; 3], detail: f32, roughness: f32, lacunarity: f32) -> f32 {
    debug_assert!(detail.is_finite() && (0.0..=DETAIL_MAX).contains(&detail));
    let full_octaves = detail.floor();
    let partial = detail - full_octaves;
    let octave_count = full_octaves as u32 + u32::from(partial > 0.0);
    let mut amplitude = 1.0f32;
    let mut amplitude_sum = 0.0f32;
    let mut weighted_sum = 0.0f32;
    let mut sample = p;
    for octave in 0..octave_count {
        let weight = if octave == octave_count - 1 && partial > 0.0 {
            partial
        } else {
            1.0
        };
        weighted_sum += amplitude * weight * value_noise(seed, sample);
        amplitude_sum += amplitude * weight;
        amplitude *= roughness;
        sample = [
            sample[0] * lacunarity,
            sample[1] * lacunarity,
            sample[2] * lacunarity,
        ];
    }
    if amplitude_sum == 0.0 {
        // Only reachable when detail == 0: no octaves, defined as the
        // neutral mid value so the field stays total and finite.
        return 0.5;
    }
    weighted_sum / amplitude_sum
}
