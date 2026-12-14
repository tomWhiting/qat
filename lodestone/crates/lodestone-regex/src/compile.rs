//! Compile backwards from each expression's continuation. A fixed visit
//! budget also covers repeated empty groups that emit no instructions.
use super::{Error, ErrorKind, LIMIT, Regex, parse::Expr};

#[derive(Debug)]
pub enum Op {
    Byte([u64; 4], usize),
    Boundary {
        end: bool,
        next: usize,
    },
    Split(usize, usize),
    Enter(usize),
    Tag {
        slot: usize,
        close: bool,
        next: usize,
    },
    Loop {
        body: usize,
        exit: usize,
        lazy: bool,
    },
    Assert {
        entry: usize,
        width: usize,
        behind: bool,
        negative: bool,
        next: usize,
    },
    Accept,
}

fn width(expr: &Expr) -> Option<usize> {
    match expr {
        Expr::Byte(_) => Some(1),
        Expr::Group { expr, .. } => width(expr),
        Expr::Start | Expr::End | Expr::Look { .. } => Some(0),
        Expr::Seq(parts) => parts
            .iter()
            .try_fold(0usize, |n, p| n.checked_add(width(p)?)),
        Expr::Alt(branches) => {
            let n = width(branches.first()?)?;
            branches
                .iter()
                .skip(1)
                .all(|b| width(b) == Some(n))
                .then_some(n)
        }
        Expr::Repeat { expr, min, max, .. } => {
            if *max == Some(0) {
                return Some(0);
            }
            let n = width(expr)?;
            if *max == Some(*min) || n == 0 {
                n.checked_mul(*min)
            } else {
                None
            }
        }
    }
}

// Check even dead branches such as (?!a+){0} before lowering.
fn validate(expr: &Expr) -> Result<(), Error> {
    match expr {
        Expr::Look { expr, span, .. } => match width(expr) {
            Some(0..=LIMIT) => Ok(()),
            n => Err(Error {
                span: span.clone(),
                kind: if n.is_none() {
                    ErrorKind::VariableWidth
                } else {
                    ErrorKind::Limit
                },
            }),
        },
        Expr::Alt(parts) | Expr::Seq(parts) => parts.iter().try_for_each(validate),
        Expr::Group { expr, .. } | Expr::Repeat { expr, .. } => validate(expr),
        _ => Ok(()),
    }
}

struct Compiler {
    #[expect(
        clippy::disallowed_types,
        reason = "emit caps instructions before each push"
    )]
    code: Vec<Op>,
    visits: usize,
    size: usize,
}

pub fn program(expr: &Expr, size: usize) -> Result<Regex, Error> {
    #[expect(
        clippy::disallowed_types,
        reason = "emit enforces the program bound before each push"
    )]
    let mut c = Compiler {
        code: Vec::new(),
        visits: 4 * LIMIT,
        size,
    };
    validate(expr)?;
    let end = c.emit(Op::Accept)?;
    let entry = c.expr(expr, end)?;
    let left = c
        .code
        .iter()
        .filter_map(|op| match op {
            Op::Assert {
                behind: true,
                width,
                ..
            } => Some(*width),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    Ok(Regex {
        entry,
        left,
        code: c.code.into(),
    })
}

const fn split(body: usize, next: usize, lazy: bool) -> Op {
    if lazy {
        Op::Split(next, body)
    } else {
        Op::Split(body, next)
    }
}

impl Compiler {
    const fn limit(&self) -> Error {
        Error {
            span: 0..self.size,
            kind: ErrorKind::Limit,
        }
    }

    fn emit(&mut self, op: Op) -> Result<usize, Error> {
        let pc = self.code.len();
        if pc >= LIMIT {
            return Err(self.limit());
        }
        self.code.push(op);
        Ok(pc)
    }

    fn expr(&mut self, expr: &Expr, next: usize) -> Result<usize, Error> {
        self.visits = self.visits.checked_sub(1).ok_or_else(|| self.limit())?;
        match expr {
            Expr::Byte(set) => self.emit(Op::Byte(*set, next)),
            Expr::Group { slot, expr } => {
                let close = self.emit(Op::Tag {
                    slot: *slot,
                    close: true,
                    next,
                })?;
                let body = self.expr(expr, close)?;
                self.emit(Op::Tag {
                    slot: *slot,
                    close: false,
                    next: body,
                })
            }
            Expr::Start | Expr::End => self.emit(Op::Boundary {
                end: matches!(expr, Expr::End),
                next,
            }),
            Expr::Seq(parts) => parts
                .iter()
                .rev()
                .try_fold(next, |tail, p| self.expr(p, tail)),
            Expr::Alt(branches) => {
                let mut arms = branches.iter().rev();
                let mut tail = self.expr(arms.next().expect("nonempty alternation"), next)?;
                for arm in arms {
                    let first = self.expr(arm, next)?;
                    tail = self.emit(Op::Split(first, tail))?;
                }
                Ok(tail)
            }
            Expr::Repeat {
                expr,
                min,
                max,
                lazy,
            } => self.repeat(expr, *min, *max, *lazy, next),
            Expr::Look {
                expr,
                behind,
                negative,
                ..
            } => {
                let width = width(expr).expect("validated fixed-width assertion");
                let entry = self.expr(expr, 0)?;
                self.emit(Op::Assert {
                    entry,
                    width,
                    behind: *behind,
                    negative: *negative,
                    next,
                })
            }
        }
    }

    fn repeat(
        &mut self,
        expr: &Expr,
        mut min: usize,
        max: Option<usize>,
        lazy: bool,
        next: usize,
    ) -> Result<usize, Error> {
        let mut tail = next;
        if let Some(max) = max {
            for _ in min..max {
                let body = self.expr(expr, tail)?;
                tail = self.emit(split(body, next, lazy))?;
            }
        } else {
            // Compile star as an optional plus. A nullable body can reach
            // the exit before its lower-priority consuming alternatives.
            let back = self.emit(Op::Accept)?;
            let first = self.expr(expr, back)?;
            let body = self.emit(Op::Enter(first))?;
            self.code[back] = Op::Loop {
                body,
                exit: next,
                lazy,
            };
            tail = if min == 0 {
                self.emit(split(body, next, lazy))?
            } else {
                min -= 1;
                body
            };
        }
        for _ in 0..min {
            tail = self.expr(expr, tail)?;
        }
        Ok(tail)
    }
}
