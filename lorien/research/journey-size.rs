//! Inline storage only. The candidate array is live during planning.
use lorien::{Journey, Motion};
use lorien_components::Composition;

fn report<const N: usize, const L: usize>() {
    let route = size_of::<Journey<N, L>>();
    let mounted = size_of::<Composition<u8, N, L>>();
    let candidate = size_of::<[Option<Motion<N>>; L]>();
    println!("{N:>3} {L:>3} {route:>10} {mounted:>12} {candidate:>10}");
}

fn main() {
    println!("  N   L    journey  composition  candidate");
    report::<7, 2>();
    report::<10, 2>();
    report::<10, 8>();
    report::<100, 2>();
}
