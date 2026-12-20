//! Turns the facts an extractor recorded about a TypeScript SDK into a Rust
//! crate, the ledger of what was decided and the cases that verify it. The
//! same facts and settings give the same bytes.

pub mod cases;
pub mod emit;
pub mod error;
pub mod facts;
pub mod ledger;
pub mod lower;
pub mod operation;
pub mod render;
pub mod text;
pub mod tree;
pub mod value;

use std::collections::BTreeMap;
use std::path::PathBuf;

use ferry_rt::Json;

pub use crate::error::Error;
use crate::facts::Facts;
use crate::lower::Mutation;

/// Where the reconciled specification comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spec {
    /// A file holding what reconciliation returned.
    Reconciled(PathBuf),
    /// Generate from the SDK alone.
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Directory holding `facts.json` and `recorded.json`.
    pub facts: PathBuf,
    /// The runtime crate: its `src/*.rs` and `conform.rs` are copied.
    pub runtime: PathBuf,
    /// Where the generated crate is written.
    pub out: PathBuf,
    /// Where `replay.json` and `fixtures.json` are written.
    pub cases: PathBuf,
    pub spec: Spec,
    /// `<definition id>.<member>` to leave out.
    pub drop_field: Option<String>,
    /// `<definition id>=<value>` to leave out.
    pub drop_variant: Option<String>,
}

/// Everything one run writes.
pub struct Output {
    /// The generated tree, by path.
    pub files: BTreeMap<String, String>,
    pub replay: String,
    pub fixtures: String,
    /// One line saying what was generated.
    pub summary: String,
}

/// The two halves of a removal target, split at the last `separator`. With
/// no separator the first half loses its last character, as the first
/// implementation's slicing gave.
fn split_target(target: &str, separator: char) -> (String, String) {
    match target.rfind(separator) {
        Some(at) => (
            target[..at].to_owned(),
            target[at + separator.len_utf8()..].to_owned(),
        ),
        None => {
            let mut head = target.to_owned();
            head.pop();
            (head, target.to_owned())
        }
    }
}

/// The removal a run was asked for, with the provenance lines that name it.
pub fn mutation(drop_field: Option<&str>, drop_variant: Option<&str>) -> (Mutation, Vec<String>) {
    let mut mutation = Mutation::default();
    let mut lines = Vec::new();
    if let Some(target) = drop_field.filter(|target| !target.is_empty()) {
        let (def, field) = split_target(target, '.');
        lines.push(format!("mutation: member {field} of {def} removed"));
        mutation.drop_field = Some((def, field));
    }
    if let Some(target) = drop_variant.filter(|target| !target.is_empty()) {
        let (def, value) = split_target(target, '=');
        lines.push(format!("mutation: variant {value} of {def} removed"));
        mutation.drop_variant = Some((def, value));
    }
    (mutation, lines)
}

/// What the generator reads, already parsed.
pub struct Inputs<'a> {
    pub facts: &'a Json,
    pub recorded: &'a Json,
    /// What reconciliation with the specification returned, when there is one.
    pub reconciled: Option<&'a Json>,
    /// Runtime source files by name.
    pub runtime: &'a [(String, String)],
    /// Source of the conformance runner.
    pub conform: &'a str,
    pub drop_field: Option<&'a str>,
    pub drop_variant: Option<&'a str>,
}

/// Generates the tree and the cases from parsed inputs. Nothing is read or
/// written.
pub fn generate(inputs: &Inputs<'_>) -> Result<Output, Error> {
    let facts = Facts::read(inputs.facts)?;
    let (mutation, removed) = mutation(inputs.drop_field, inputs.drop_variant);
    let mut provenance = facts.provenance.clone();
    provenance.extend(removed);
    let emitted = emit::emit(&emit::Input {
        facts: &facts,
        reconciled: inputs.reconciled,
        runtime: inputs.runtime,
        conform: inputs.conform,
        provenance: &provenance,
        mutation,
    });
    let ledger = ledger::build(&facts, &emitted, inputs.reconciled, &provenance);
    let replay = cases::transcript(&facts.api, &cases::replay(&facts, &emitted));
    let fixtures = cases::transcript(&facts.api, &cases::fixtures(inputs.recorded, &emitted)?);
    let ops = &emitted.ops;
    let requests = ops.iter().filter(|op| op.request == "generated").count();
    let responses = ops
        .iter()
        .filter(|op| matches!(op.response, "generated" | "stream" | "raw"))
        .count();
    let items = emitted.types.items().len();
    let mut files = emitted.files;
    files.insert("ledger.json".to_owned(), ledger::ledger_text(&ledger));
    let summary = format!(
        "{}: {} files; operations {}, requests generated {requests}, responses generated {responses}; rust items {items}",
        facts.api,
        files.len(),
        ops.len(),
    );
    Ok(Output {
        files,
        replay,
        fixtures,
        summary,
    })
}

/// Reads the inputs a run names, generates, and writes the tree and cases.
pub fn run(options: &Options) -> Result<String, Error> {
    let facts = tree::read_json(&options.facts.join("facts.json"))?;
    let recorded = tree::read_json(&options.facts.join("recorded.json"))?;
    let reconciled = match &options.spec {
        Spec::Reconciled(path) => Some(tree::read_json(path)?),
        Spec::None => None,
    };
    let runtime = tree::read_runtime(&options.runtime)?;
    let conform = tree::read_text(&options.runtime.join("conform.rs"))?;
    let output = generate(&Inputs {
        facts: &facts,
        recorded: &recorded,
        reconciled: reconciled.as_ref(),
        runtime: &runtime,
        conform: &conform,
        drop_field: options.drop_field.as_deref(),
        drop_variant: options.drop_variant.as_deref(),
    })?;
    tree::write_tree(&options.out, &output.files)?;
    tree::write_file(&options.cases.join("replay.json"), &output.replay)?;
    tree::write_file(&options.cases.join("fixtures.json"), &output.fixtures)?;
    Ok(format!("{} to {}", output.summary, options.out.display()))
}
