//! The damaged copies: the same seed and number give the same copy on every machine.

/// splitmix64.
pub(crate) struct Dice(pub u64);

impl Dice {
    pub(crate) fn roll(&mut self) -> u64 {
        // tunables: const (maths: splitmix64 constants)
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Below `n`; 0 for an `n` of 0.
    #[allow(clippy::cast_possible_truncation)] // less than a usize
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.roll() % (n.max(1) as u64)) as usize
    }

    fn of<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.below(list.len())]
    }

    /// A stretch of at most `most` of `len` bytes.
    fn stretch(&mut self, len: usize, most: usize) -> std::ops::Range<usize> {
        let from = self.below(len);
        from..(from + 1 + self.below(most)).min(len)
    }
}

/// Lengths and counts no file has, and those next to an edge.
const NUMBERS: [u64; 14] =
    [0, 1, 2, 0x7f, 0xff, 0x7fff, 0xffff, 0xff_ffff, 0x0fff_ffff, 0x7fff_ffff, 0xffff_ffff, 1 << 40, i64::MAX as u64, u64::MAX];

/// A damaged copy of `good` and what was done to it.
pub(crate) fn bytes(good: &[u8], dice: &mut Dice) -> (Vec<u8>, String) {
    let mut out = good.to_vec();
    let len = good.len();
    let what = match dice.below(11) {
        0 => {
            out.truncate(dice.below(len));
            format!("cut after {} bytes", out.len())
        }
        1 | 2 => {
            let flips = 1 + dice.below(4);
            let at: Vec<usize> = (0..flips).map(|_| dice.below(len)).collect();
            at.iter().for_each(|&i| out[i] ^= 1 << dice.below(8));
            format!("bits flipped at {at:?}")
        }
        3 | 4 | 5 | 6 => {
            // Most numbers of a file lie at a multiple of four.
            let at = if dice.below(4) == 0 { dice.below(len) } else { dice.below(len) & !3 };
            let (n, wide) = (dice.of(&NUMBERS), dice.of(&[1, 2, 4, 4, 4, 8]));
            for (to, from) in out[at..].iter_mut().zip(&n.to_le_bytes()[..wide]) {
                *to = *from;
            }
            format!("the {wide} bytes at {at} say {n}")
        }
        7 => {
            // The largest number of a format that writes seven bits a byte.
            let at = dice.below(len);
            let (wide, last) = dice.of(&[(4, 0x0f), (9, 0x01), (3, 0x01)]);
            out.splice(at..(at + 1), std::iter::repeat_n(0xff, wide).chain([last]));
            format!("a long number at {at}")
        }
        8 => {
            let r = dice.stretch(len, 32);
            out[r.clone()].iter_mut().for_each(|b| *b = dice.roll().to_le_bytes()[0]);
            format!("noise at {r:?}")
        }
        9 => {
            let r = dice.stretch(len, 64);
            out.drain(r.clone());
            format!("{r:?} is missing")
        }
        _ => {
            let r = dice.stretch(len, 64);
            let copy = out[r.clone()].to_vec();
            out.splice(r.start..r.start, copy);
            format!("{r:?} is there twice")
        }
    };
    (out, what)
}

/// What stands in for a value of a text.
const WORDS: [&str; 26] = [
    "0", "-1", "1", "255", "65536", "4294967295", "4294967296", "18446744073709551615", "99999999999999999999999", "1000000000", "1e30", "1e308", "1e999", "-1e999",
    "1e-45", "-0.0", "NaN", "inf", "-inf", "nan", "true", "\"\"", "\"word\"", "[]", "{}", "()",
];

/// Stretches of a text one can swap: numbers, words and quoted words.
fn words(text: &[u8]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let from = i;
        if text[i] == b'"' {
            i += 1;
            while i < text.len() && text[i] != b'"' {
                i += 1;
            }
            i = (i + 1).min(text.len());
        } else {
            while i < text.len() && (text[i].is_ascii_alphanumeric() || b"_.-+".contains(&text[i])) {
                i += 1;
            }
        }
        if i > from { out.push(from..i) } else { i += 1 }
    }
    out
}

/// A damaged copy of the text `good` and what was done to it.
pub(crate) fn text(good: &[u8], dice: &mut Dice) -> (Vec<u8>, String) {
    let mut out = good.to_vec();
    let at = |r: &std::ops::Range<usize>| good[..r.start].iter().filter(|&&b| b == b'\n').count() + 1;
    let words = words(good);
    if words.is_empty() {
        return bytes(good, dice);
    }
    let numbers: Vec<_> = words.iter().filter(|r| good[r.start].is_ascii_digit() || good[r.start] == b'-').cloned().collect();
    let what = match dice.below(12) {
        0 | 1 => return bytes(good, dice),
        2..=5 => {
            let from = if numbers.is_empty() || dice.below(3) == 0 { &words } else { &numbers };
            let (r, word) = (from[dice.below(from.len())].clone(), dice.of(&WORDS));
            out.splice(r.clone(), word.bytes());
            format!("line {}: {:?} became {word}", at(&r), String::from_utf8_lossy(&good[r.clone()]))
        }
        6 => {
            let (a, b) = (words[dice.below(words.len())].clone(), words[dice.below(words.len())].clone());
            out.splice(a.clone(), good[b.clone()].iter().copied());
            format!("line {}: {:?} became {:?}", at(&a), String::from_utf8_lossy(&good[a.clone()]), String::from_utf8_lossy(&good[b]))
        }
        7 | 8 => {
            let signs: Vec<usize> = (0..good.len()).filter(|&i| b"()[]{}\"',:=#/".contains(&good[i])).collect();
            let i = if signs.is_empty() { 0 } else { signs[dice.below(signs.len())] };
            let sign = char::from(good[i]);
            if dice.below(2) == 0 {
                out.remove(i);
                format!("line {}: a {sign} is missing", at(&(i..i)))
            } else {
                out.insert(i, good[i]);
                format!("line {}: a {sign} is there twice", at(&(i..i)))
            }
        }
        9 | 10 => {
            let r = words[dice.below(words.len())].clone();
            let (open, close) = dice.of(&[("[", "]"), ("(", ")"), ("{", "}"), ("{\"a\":", "}"), ("{a=", "}"), ("Some(", ")"), ("(a:", ")"), ("/*", "*/"), ("a.", ""), ("[[", "]]")]);
            let deep = dice.of(&[64, 200, 5_000, 100_000]);
            let inside = if dice.below(4) == 0 { String::new() } else { format!("1{}", close.repeat(deep)) };
            out.splice(r.clone(), open.repeat(deep).bytes().chain(inside.bytes()));
            format!("line {}: {open} {deep} times", at(&r))
        }
        _ => {
            let lines: Vec<&[u8]> = good.split_inclusive(|&b| b == b'\n').collect();
            let (i, j) = (dice.below(lines.len()), dice.below(lines.len()));
            let mut to = lines.clone();
            to[i] = lines[j];
            out = to.concat();
            format!("line {} became line {}", i + 1, j + 1)
        }
    };
    (out, what)
}
