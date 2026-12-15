//! The one name pattern of record files (`*`, `?`) over asset paths.

/// `pattern` matches all of `text`: `*` any run of characters, `?` one; ASCII case and `\` vs `/` ignored.
pub fn glob(pattern: &str, text: &str) -> bool {
    let norm = |s: &str| -> Vec<u8> { s.bytes().map(|b| if b == b'\\' { b'/' } else { b.to_ascii_lowercase() }).collect() };
    let (p, t) = (norm(pattern), norm(text));
    // Iterative wildcard match with one backtrack point (the last `*`).
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_matches_whole_paths() {
        assert!(glob("meshes/l/*lantern*.nif", "Meshes\\L\\light_com_lantern_02.NIF"));
        assert!(glob("a?c", "abc") && !glob("a?c", "abbc"));
        assert!(glob("*", "") && !glob("a", "") && !glob("x*.nif", "ax.nif"));
    }
}
