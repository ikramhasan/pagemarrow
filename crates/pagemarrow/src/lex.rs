//! Learned lexicon: 32-bit token hash -> signed log-odds, in a compact open-addressing table.
#[inline]
pub fn mix(h: u32, b: u8) -> u32 {
    (h ^ b as u32).wrapping_mul(0x0100_0193)
}
pub const SEED_TEXT: u32 = 0x811C_9DC5;
pub const SEED_CLASS: u32 = 0x1234_5677;
#[inline]
pub fn fin(h: u32) -> u32 {
    let h = (h ^ (h >> 15)).wrapping_mul(0x85EB_CA6B);
    let h = h ^ (h >> 13);
    if h == 0 {
        1
    } else {
        h
    }
}

#[derive(Default, Clone)]
pub struct Lexicon {
    keys: Vec<u32>,
    vals: Vec<i8>,
    mask: usize,
}
impl Lexicon {
    pub fn new(items: &[(u32, i8)]) -> Self {
        let cap = (items.len() * 2).next_power_of_two().max(16);
        let mut l = Lexicon { keys: vec![0; cap], vals: vec![0; cap], mask: cap - 1 };
        for &(k, v) in items {
            let mut i = k as usize & l.mask;
            while l.keys[i] != 0 {
                i = (i + 1) & l.mask;
            }
            l.keys[i] = k;
            l.vals[i] = v;
        }
        l
    }
    /// Log-odds in 1/16 nats, or None when the token is unknown.
    #[inline]
    pub fn get(&self, h: u32) -> Option<i8> {
        if self.keys.is_empty() {
            return None;
        }
        let mut i = h as usize & self.mask;
        loop {
            let k = self.keys[i];
            if k == h {
                return Some(self.vals[i]);
            }
            if k == 0 {
                return None;
            }
            i = (i + 1) & self.mask;
        }
    }
}
/// Visit hashes of class/id tokens: each whole token, plus its parts split on '-', '_', digits and camelCase.
pub fn class_tokens(s: &str, mut f: impl FnMut(u32)) {
    for t in s.split_ascii_whitespace().take(24) {
        if t.len() > 48 {
            continue;
        }
        let mut whole = SEED_CLASS;
        let mut part = SEED_CLASS;
        let (mut len, mut parts, mut prev_low) = (0, 0, false);
        for &c in t.as_bytes() {
            let up = c.is_ascii_uppercase();
            let l = c.to_ascii_lowercase();
            whole = mix(whole, l);
            if !l.is_ascii_alphabetic() || (up && prev_low) {
                if len > 1 {
                    f(fin(part));
                }
                if len > 0 {
                    parts += 1;
                }
                part = SEED_CLASS;
                len = 0;
            }
            if l.is_ascii_alphabetic() {
                part = mix(part, l);
                len += 1;
            }
            prev_low = l.is_ascii_alphabetic() && !up;
        }
        if parts == 0 {
            f(fin(whole));
        } else {
            if len > 1 {
                f(fin(part));
            }
            f(fin(whole ^ 0x5bd1));
        }
    }
}
