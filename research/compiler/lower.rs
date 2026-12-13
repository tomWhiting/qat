//! Compiled inside a scratch copy of lodestone-jq. No second parser.
use super::{Instruction, Op, Query};

#[derive(Clone, Copy, Debug)]
pub struct Plan<'q> {
    pub array: &'q str,
    pub test: &'q str,
    pub expected: &'q str,
    pub project: &'q str,
    pub offsets: [usize; 3],
}

impl<'q> Query<'q> {
    pub fn lower(&self) -> Option<Plan<'q>> {
        let [a, b, c, d] = <&[Instruction; 4]>::try_from(&self.ops[..self.len]).ok()?;
        let (Op::Field(array), Op::Each, Op::Select(test, expected), Op::Field(project)) =
            (a.op, b.op, c.op, d.op)
        else {
            return None;
        };
        Some(Plan {
            array,
            test,
            expected,
            project,
            offsets: [a.offset, b.offset, c.offset],
        })
    }
}
