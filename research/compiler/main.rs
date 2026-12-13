#[cfg(not(test))]
mod bench;
#[cfg(test)]
mod check;
mod flat;
mod fused;
#[cfg(heap_peak)]
#[path = "../matcher/heap.rs"]
mod heap;
mod keys;
#[cfg(all(native, not(test), not(heap_peak)))]
mod member;
#[cfg(native)]
mod native;
mod reuse;
#[cfg(test)]
mod shapes;
#[cfg(native)]
mod tier;

use fused::Fused;
use keys::{Decoded, constants};
use lodestone_jq::{Limits, Query};
use lodestone_json::Value;
#[cfg(native)]
use native::Native;

const FILTER: &str = r#".messages[] | select(.role == "assistant") | .content"#;
#[cfg(not(test))]
fn main() {
    #[cfg(all(native, not(heap_peak)))]
    if std::env::args().nth(1).as_deref() == Some("--membership") {
        return member::run();
    }
    bench::run()
}

fn corpus() -> [(&'static str, String); 8] {
    let yes = r#"{"role":"assistant","content":1,"id":0}"#;
    let no = r#"{"role":"user","content":1,"id":0}"#;
    let slow = r#"{"ro\u006ce":"assistant","c\u006fntent":1,"id":0}"#;
    let doc = |items: Vec<&str>| format!(r#"{{"messages":[{}]}}"#, items.join(","));
    let text = format!(
        r#"{{"content":"{}","role":"assistant"}}"#,
        "abcd".repeat(128)
    );
    let nested = r#"{"role":"assistant","content":{"nested":[1,2]}}"#;
    let big = format!(r#"{{"role":"user","content":"{}"}}"#, "x".repeat(65536));
    [
        ("short", doc(vec![yes])),
        ("dense", doc(vec![yes; 128])),
        ("late", doc([vec![no; 127], vec![yes]].concat())),
        ("reject", doc(vec![no; 128])),
        ("mixed", doc([yes, slow].repeat(64))),
        ("text", doc(vec![&text; 32])),
        ("nested", doc(vec![nested; 128])),
        ("tail", doc(vec![yes, &big, yes])),
    ]
}
