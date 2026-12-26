//! Oblivious decision forest over byte-quantised columns. Every tree is `depth` comparisons applied to all blocks at once.
/// (feature slot, threshold bin) per level, and the leaves padded to 256 so a byte index needs no bounds check.
type Tree = (Vec<(u16, u8)>, Box<[f32; 256]>);

pub struct Forest {
    /// Per used feature: source column and its sorted borders.
    borders: Vec<(u16, Vec<f32>)>,
    trees: Vec<Tree>,
    bias: f32,
}
pub struct Reader<'a> {
    pub b: &'a [u8],
    pub i: usize,
}
impl Reader<'_> {
    pub fn u8(&mut self) -> Option<u8> {
        let v = *self.b.get(self.i)?;
        self.i += 1;
        Some(v)
    }
    pub fn u16(&mut self) -> Option<u16> {
        let v = self.b.get(self.i..self.i + 2)?;
        self.i += 2;
        Some(u16::from_le_bytes(v.try_into().ok()?))
    }
    pub fn u32(&mut self) -> Option<u32> {
        let v = self.b.get(self.i..self.i + 4)?;
        self.i += 4;
        Some(u32::from_le_bytes(v.try_into().ok()?))
    }
    pub fn f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.u32()?))
    }
}
impl Forest {
    pub fn read(r: &mut Reader) -> Option<Forest> {
        let nf = r.u16()? as usize;
        let mut borders = Vec::with_capacity(nf);
        for _ in 0..nf {
            let c = r.u16()?;
            let k = r.u8()? as usize;
            borders.push((c, (0..k).map(|_| r.f32()).collect::<Option<Vec<_>>>()?));
        }
        let nt = r.u16()? as usize;
        let scale = r.f32()?;
        let bias = r.f32()?;
        let mut trees = Vec::with_capacity(nt);
        for _ in 0..nt {
            let d = r.u8()? as usize;
            let sp = (0..d).map(|_| Some((r.u16()?, r.u8()?))).collect::<Option<Vec<_>>>()?;
            let lv = (0..1usize << d).map(|_| Some(r.u16()? as i16 as f32 * scale)).collect::<Option<Vec<_>>>()?;
            if d > 8 || sp.iter().any(|x| x.0 as usize >= nf) {
                return None;
            }
            let mut leaves = Box::new([0f32; 256]);
            leaves[..lv.len()].copy_from_slice(&lv);
            trees.push((sp, leaves));
        }
        Some(Forest { borders, trees, bias })
    }
    /// Which source columns the forest reads.
    pub fn used(&self) -> Vec<bool> {
        let m = self.borders.iter().map(|b| b.0 as usize + 1).max().unwrap_or(0);
        let mut v = vec![false; m];
        for b in &self.borders {
            v[b.0 as usize] = true;
        }
        v
    }
    /// Probabilities for all rows.
    pub fn predict(&self, cols: &[Vec<f32>], n: usize) -> Vec<f32> {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("bmi2") {
            // SAFETY: guarded by the runtime check above; the body is ordinary safe Rust.
            return unsafe { self.predict_avx2(cols, n) };
        }
        self.run(cols, n)
    }
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2,bmi2")]
    unsafe fn predict_avx2(&self, cols: &[Vec<f32>], n: usize) -> Vec<f32> {
        self.run(cols, n)
    }
    #[inline(always)]
    fn run(&self, cols: &[Vec<f32>], n: usize) -> Vec<f32> {
        const L: usize = 32;
        let nb = n.div_ceil(L);
        let mut q = vec![[0u8; L]; self.borders.len() * nb];
        for (f, (c, bd)) in self.borders.iter().enumerate() {
            let col = &cols[*c as usize];
            let out = &mut q[f * nb..(f + 1) * nb];
            for (ch, o) in col.chunks(L).zip(out) {
                let mut x = [f32::NEG_INFINITY; L];
                x[..ch.len()].copy_from_slice(ch);
                let mut y = [0i32; L];
                for &b in bd {
                    for j in 0..L {
                        y[j] += (x[j] > b) as i32;
                    }
                }
                for j in 0..L {
                    o[j] = y[j] as u8;
                }
            }
        }
        let mut score = vec![[self.bias; L]; nb];
        for (sp, lv) in &self.trees {
            for (k, sc) in score.iter_mut().enumerate() {
                let mut ix = [0u8; L];
                for (b, &(f, t)) in sp.iter().enumerate() {
                    let col = &q[f as usize * nb + k];
                    let bit = 1u8 << b;
                    for j in 0..L {
                        ix[j] |= if col[j] > t { bit } else { 0 };
                    }
                }
                for j in 0..L {
                    sc[j] += lv[ix[j] as usize];
                }
            }
        }
        score.iter().flatten().take(n).map(|x| 1.0 / (1.0 + (-x).exp())).collect()
    }
}
