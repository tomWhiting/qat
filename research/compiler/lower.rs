//! Compiled inside a scratch copy of lodestone-jq. No second parser.
use super::{Error, Instruction, Limits, Op, Output, Query, Run, Value};

#[derive(Clone, Copy)]
pub struct Plan<'q> {
    query: &'q Query<'q>,
    pub array: &'q str,
    pub test: &'q str,
    pub expected: &'q str,
    pub project: &'q str,
    pub offsets: [usize; 3],
}

impl Query<'_> {
    pub fn lower(&self) -> Option<Plan<'_>> {
        let [a, b, c, d] = <&[Instruction; 4]>::try_from(&self.ops[..self.len]).ok()?;
        if [a, b, c, d].iter().any(|op| op.optional) {
            return None;
        }
        let (Op::Field(array), Op::Each, Op::Select(test, expected), Op::Field(project)) =
            (a.op, b.op, c.op, d.op)
        else {
            return None;
        };
        Some(Plan {
            query: self,
            array,
            test,
            expected,
            project,
            offsets: [a.offset, b.offset, c.offset],
        })
    }
}

impl<'q> Plan<'q> {
    // The fused cursor has resolved the root and charged both instructions.
    // Rejoin the interpreter at the opening of the one iterator. It owns
    // duplicate handling, all subsequent charges and the publication check.
    pub fn resume_object<'a>(
        &self,
        value: Value<'a>,
        remaining: Limits,
    ) -> Result<Run<'q, 'a, 1>, Error> {
        let mut run = self.query.start::<1>(value, remaining);
        run.initial = None;
        run.iterate(Output::Source(value), 1, self.offsets[1], false)?;
        Ok(run)
    }
}
