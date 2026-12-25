//! The little linear algebra it takes, in `f64`, and the random numbers.

/// Solves `matrix x = column` for each of `columns` (`matrix` symmetric, positive, row by row). `None`: it is not positive.
pub fn solve(matrix: &[Vec<f64>], columns: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let size = matrix.len();
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    // Cholesky: matrix = low times its transpose.
    let mut low = vec![vec![0.0; size]; size];
    for i in 0..size {
        for j in 0..=i {
            let rest = matrix[i][j] - dot(&low[i][..j], &low[j][..j]);
            if i != j {
                low[i][j] = rest / low[j][j];
            } else if rest > 0.0 {
                low[i][i] = rest.sqrt();
            } else {
                return None;
            }
        }
    }
    let one = |column: &Vec<f64>| {
        let mut x = column.clone();
        for i in 0..size {
            x[i] = (x[i] - dot(&low[i][..i], &x[..i])) / low[i][i];
        }
        for i in (0..size).rev() {
            let known: f64 = (i + 1..size).map(|k| low[k][i] * x[k]).sum();
            x[i] = (x[i] - known) / low[i][i];
        }
        x
    };
    Some(columns.iter().map(one).collect())
}

/// `count` standard normal numbers, the same for the same seed on every machine (`SplitMix64`, then Marsaglia's polar method).
pub fn normals(seed: u64, count: usize) -> Vec<f64> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    #[expect(clippy::cast_precision_loss, reason = "53 bits are kept")]
    let mut unit = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 52) as f64 - 1.0
    };
    let mut out = Vec::with_capacity(count + 1);
    while out.len() < count {
        let (a, b) = (unit(), unit());
        let s = a * a + b * b;
        if s > 0.0 && s < 1.0 {
            let k = (-2.0 * s.ln() / s).sqrt();
            out.extend([a * k, b * k]);
        }
    }
    out.truncate(count);
    out
}
