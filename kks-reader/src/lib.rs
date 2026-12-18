//! A reader for listening to a long answer while keeping the original in
//! reach. This library holds everything except the terminal: the command adapter
//! writes its prompt concurrently with the reply. Hosts supply the model, the
//! voice, the player and the clipboard through the traits below. The reader
//! itself uses [`native::Kokoro`] and [`native::Queue`]. The synthetic
//! engine and the hand-driven clocks exist for checks. A saved message shown
//! beside the reading has no audio and uses one of those clocks too.
//!
//! | Interface | Trait | Supplied here |
//! |---|---|---|
//! | Source | [`source::Source`] | file, stdin, memory, clipboard command |
//! | Segmenter | [`document::Segmenter`] | [`document::Markdown`] |
//! | Transformation | [`transform::Transformer`] | direct, recorded reply, command |
//! | Synthesis | [`speech::SpeechEngine`] | Kokoro with word times, and check doubles |
//! | Player | [`clock::PlaybackClock`] | mpv file queue, and check doubles |
//! | Store | [`store::SessionStore`] | directory, memory |

#![forbid(unsafe_code)]

pub mod adapters;
pub mod check;
pub mod clock;
pub mod document;
pub mod json;
pub mod messages;
pub mod native;
pub mod protocol;
pub mod reader;
pub mod render;
pub mod rendition;
pub mod sentence;
pub mod source;
pub mod speech;
pub mod store;
pub mod transform;
