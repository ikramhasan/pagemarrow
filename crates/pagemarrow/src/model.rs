//! Model file: magic, lexicon, stage-1 forest, stage-2 forest.
use crate::forest::{Forest, Reader};
use crate::lex::Lexicon;
pub struct Model {
    pub lex: Lexicon,
    pub stage1: Option<Forest>,
    pub stage2: Option<Forest>,
    pub need: Vec<bool>,
}
impl Model {
    pub fn parse(b: &[u8]) -> Option<Model> {
        let mut r = Reader { b, i: 0 };
        if r.u32()? != 0x574F_524D {
            return None;
        }
        let n = r.u32()? as usize;
        let items = (0..n).map(|_| Some((r.u32()?, r.u8()? as i8))).collect::<Option<Vec<_>>>()?;
        let k = r.u8()?;
        let stage1 = if k > 0 { Some(Forest::read(&mut r)?) } else { None };
        let stage2 = if k > 1 { Some(Forest::read(&mut r)?) } else { None };
        // the stacked stage reads first-stage columns too, so only a single-stage model can skip any
        let need = match (&stage1, &stage2) {
            (Some(f), None) => f.used(),
            _ => Vec::new(),
        };
        Some(Model { need, lex: Lexicon::new(&items), stage1, stage2 })
    }
}
