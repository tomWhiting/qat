//! How an SDK value was seen to be rewritten on its way to the wire.

use std::rc::Rc;

use ferry_rt::Json;

use crate::ir::truthy;
use crate::js;

#[derive(Debug)]
pub struct Transfer {
    pub kind: TransferKind,
    /// `JSON.stringify` of the transfer, which tells two transfers apart.
    text: String,
}

#[derive(Debug)]
pub enum TransferKind {
    Same,
    Object(Mapping),
    Array(Rc<Transfer>),
    /// A rewrite that could not be derived, or a kind not known here.
    Other,
}

/// Member-by-member rewriting of an object.
#[derive(Debug, Default)]
pub struct Mapping {
    pub members: Vec<MemberTransfer>,
    /// Members seen not to be transmitted.
    pub dropped: Vec<String>,
    /// Wire members that no SDK member feeds.
    pub constants: Vec<String>,
    /// Whether members not named here are sent under their own names.
    pub rest: bool,
}

#[derive(Debug)]
pub struct MemberTransfer {
    pub wire: String,
    pub from: String,
    pub via: Rc<Transfer>,
}

impl Transfer {
    /// The transfer that changes nothing.
    pub fn same() -> Rc<Transfer> {
        Rc::new(Transfer {
            kind: TransferKind::Same,
            text: r#"{"k":"same"}"#.to_owned(),
        })
    }

    /// A mapping built here rather than read from the facts. Its constants
    /// carry no value.
    pub fn object(mapping: Mapping) -> Rc<Transfer> {
        let members: Vec<String> = mapping
            .members
            .iter()
            .map(|m| {
                format!(
                    r#"{{"wire":{},"from":{},"via":{}}}"#,
                    js::quote(&m.wire),
                    js::quote(&m.from),
                    m.via.text
                )
            })
            .collect();
        let quoted =
            |names: &[String]| names.iter().map(|name| js::quote(name)).collect::<Vec<_>>();
        let constants: Vec<String> = quoted(&mapping.constants)
            .iter()
            .map(|name| format!("[{name},null]"))
            .collect();
        let text = format!(
            r#"{{"k":"object","members":[{}],"dropped":[{}],"constants":[{}],"rest":{}}}"#,
            members.join(","),
            quoted(&mapping.dropped).join(","),
            constants.join(","),
            mapping.rest
        );
        Rc::new(Transfer {
            kind: TransferKind::Object(mapping),
            text,
        })
    }

    /// Reads a transfer from the facts. Anything unexpected reads as a
    /// rewrite that is not understood, which is compared like one.
    pub fn read(value: &Json) -> Rc<Transfer> {
        let strings = |key: &str| -> Vec<String> {
            let list = value.get(key).and_then(Json::as_array).unwrap_or(&[]);
            list.iter()
                .filter_map(Json::as_str)
                .map(str::to_owned)
                .collect()
        };
        let kind = match value.get("k").and_then(Json::as_str) {
            Some("same") => TransferKind::Same,
            Some("array") => value.get("of").map_or(TransferKind::Other, |of| {
                TransferKind::Array(Self::read(of))
            }),
            Some("object") => {
                let members = value.get("members").and_then(Json::as_array).unwrap_or(&[]);
                let constants = value
                    .get("constants")
                    .and_then(Json::as_array)
                    .unwrap_or(&[]);
                TransferKind::Object(Mapping {
                    members: members
                        .iter()
                        .map(|m| MemberTransfer {
                            wire: m
                                .get("wire")
                                .and_then(Json::as_str)
                                .unwrap_or_default()
                                .to_owned(),
                            from: m
                                .get("from")
                                .and_then(Json::as_str)
                                .unwrap_or_default()
                                .to_owned(),
                            via: m.get("via").map_or_else(Self::same, Self::read),
                        })
                        .collect(),
                    dropped: strings("dropped"),
                    constants: constants
                        .iter()
                        .filter_map(|pair| pair.as_array()?.first()?.as_str())
                        .map(str::to_owned)
                        .collect(),
                    rest: truthy(value.get("rest")),
                })
            }
            _ => TransferKind::Other,
        };
        Rc::new(Transfer {
            kind,
            text: value.to_text(),
        })
    }

    pub fn mapping(&self) -> Option<&Mapping> {
        match &self.kind {
            TransferKind::Object(mapping) => Some(mapping),
            _ => None,
        }
    }

    /// The transfer of each element, when this one rewrites an array.
    pub fn element(&self) -> Option<Rc<Transfer>> {
        match &self.kind {
            TransferKind::Array(of) => Some(Rc::clone(of)),
            _ => None,
        }
    }
}

/// The part of a walk's identity a transfer contributes: nothing when the
/// value is sent as it is.
pub fn via_key(via: Option<&Rc<Transfer>>) -> &str {
    match via {
        None => "",
        Some(transfer) if matches!(transfer.kind, TransferKind::Same) => "",
        Some(transfer) => &transfer.text,
    }
}
