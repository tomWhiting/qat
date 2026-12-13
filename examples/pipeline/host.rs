//! Example host policy. Evaluate records only on demand. Each match
//! keeps its coordinates in both the decoded string and the source record.
#[path = "index.rs"]
mod index;
use index::Text;
use lodestone_jq::{self as jq, Output, Query};
use lodestone_json::{ParseError, TextError, Value};
use lodestone_pipeline::{Action, BindError, Chain, Plan, Stage, source};
use lodestone_regex::{Order, Progress, Regex, Stream};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    RecordBytes,
    Json(ParseError),
    Filter(jq::Error),
    Text(TextError),
    MatchWork,
    Stream,
}

impl Fault {
    pub const fn is_incomplete(self) -> bool {
        match self {
            Self::Filter(e) => e.is_incomplete(),
            Self::Json(
                ParseError::Cancelled | ParseError::Invalid(lodestone_json::Error::Depth(_)),
            )
            | Self::RecordBytes
            | Self::MatchWork
            | Self::Stream => true,
            Self::Json(ParseError::Invalid(lodestone_json::Error::Syntax(_))) | Self::Text(_) => {
                false
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Hit {
    pub decoded: Range<usize>,
    pub source: Range<u64>,
}

pub fn plan<'a>(
    query: &Query<'_>,
    regex: &Regex,
    count: usize,
) -> Result<Plan<impl Chain<Input = &'a [u8], Output = Hit, Error = Fault>>, BindError> {
    source()
        .then(Select(query))?
        .then(Matches(regex))?
        .limit(count)
}

pub struct Select<'q>(pub &'q Query<'q>);

impl<'q, 'a> Stage<&'a [u8], Fault> for Select<'q> {
    type Output = Output<'a>;
    type State = (&'a [u8], Option<jq::Run<'q, 'a>>);
    const NAME: &'static str = "jq";
    const VERSION: u32 = 1;

    fn start(&self, input: &'a [u8]) -> Self::State {
        (input, None)
    }

    fn step(
        &self,
        (bytes, current): &mut Self::State,
        stop: &mut dyn FnMut() -> bool,
    ) -> Result<Action<Self::Output>, Fault> {
        if let Some(run) = current {
            return run
                .pull(stop)
                .map(|out| out.map_or(Action::Done, Action::Emit))
                .map_err(Fault::Filter);
        }
        let limits = jq::Limits::default();
        if bytes.len() > limits.input_bytes {
            return Err(Fault::RecordBytes);
        }
        let value = Value::parse_with(bytes, stop).map_err(Fault::Json)?;
        *current = Some(self.0.run(value, limits));
        Ok(Action::Continue)
    }
}

pub struct Matches<'r>(pub &'r Regex);

pub struct Search<'a> {
    token: Output<'a>,
    text: Option<Text<'a>>,
    cursor: Option<Stream>,
    restart: Option<usize>,
}

impl<'a> Stage<Output<'a>, Fault> for Matches<'_> {
    type Output = Hit;
    type State = Search<'a>;
    const NAME: &'static str = "matches";
    const VERSION: u32 = 1;

    fn start(&self, token: Output<'a>) -> Search<'a> {
        Search {
            token,
            text: None,
            cursor: None,
            restart: None,
        }
    }

    fn step(
        &self,
        search: &mut Search<'a>,
        stop: &mut dyn FnMut() -> bool,
    ) -> Result<Action<Hit>, Fault> {
        // Missing fields yield a synthetic null. Skip it. Explicit null is a type error.
        let Output::Source(token) = search.token else {
            return Ok(Action::Done);
        };
        let text = match &mut search.text {
            Some(text) => text,
            slot @ None => slot.insert(Text::new(token).map_err(Fault::Text)?),
        };
        if !text.prepare().map_err(Fault::Text)? {
            return Ok(Action::Continue);
        }
        let end = text.bytes.len();
        let stream = search
            .cursor
            .get_or_insert_with(|| self.0.stream(Order::Forward, 0..=end).with_budget(1 << 20));
        if let Some(start) = search.restart.take() {
            if start > end {
                return Ok(Action::Done);
            }
            stream.restart(Order::Forward, start..=end, 1 << 20);
        }
        let offset = stream.next_offset();
        match stream
            .feed(offset, &text.bytes[offset..], true, 1024)
            .map_err(|_| Fault::Stream)?
        {
            Progress::Yield => Ok(Action::Continue),
            Progress::Miss => Ok(Action::Done),
            Progress::NeedInput => Err(Fault::Stream),
            Progress::Exhausted => Err(Fault::MatchWork),
            Progress::Hit(decoded) => {
                // A true check is sticky in the executor. No result can escape.
                if stop() {
                    return Ok(Action::Done);
                }
                let first = text.boundary(decoded.start).map_err(Fault::Text)?;
                if stop() {
                    return Ok(Action::Done);
                }
                let source = first..text.boundary(decoded.end).map_err(Fault::Text)?;
                search.restart = Some(decoded.start + 1);
                Ok(Action::Emit(Hit { decoded, source }))
            }
        }
    }
}
