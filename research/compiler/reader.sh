#!/bin/sh
# Private release readers for research/membership.py. No installed code
# pages, lockfile edits, additional dependencies or product feature flags.
set -eu
case "$(uname -sm)" in
    "Darwin arm64"|"Linux aarch64") ;;
    *) echo "Static probe requires AArch64" >&2; exit 2 ;;
esac
out=$1
mkdir "$out"
out=$(cd "$out" && pwd)
cp -R Cargo.toml Cargo.lock .cargo src crates lodestone "$out/"
# Cargo resolves every workspace member, including the unused bench. Keep
# the scratch workspace independent of review archives and service data.
if [ -f ops-bench/Cargo.toml ]; then
    mkdir "$out/ops-bench"
    cp -R ops-bench/Cargo.toml ops-bench/src "$out/ops-bench/"
fi
here=research/compiler
cp "$here/keys.rs" "$here/fused.rs" "$here/flat.rs" "$here/native.rs" "$out/src/"
cp "$here/lower.rs" "$out/lodestone/crates/lodestone-jq/src/"
cat "$here/window.rs" >> "$out/lodestone/crates/lodestone-json/src/value.rs"
cc -c "$here/element.S" -o "$out/element.o"
ar rcs "$out/libelement.a" "$out/element.o"
cd "$out"
printf '\n#[path = "lower.rs"] mod lower;\npub use lower::Plan;\n' >> lodestone/crates/lodestone-jq/src/run.rs
printf '\npub use run::Plan;\n' >> lodestone/crates/lodestone-jq/src/lib.rs
cat >> src/main.rs <<'RS'

pub mod keys;
pub mod fused;
pub mod flat;
pub mod native;

#[cfg(rest_probe)]
struct Retire<'a>(&'a native::Direct<'a>, std::cell::Cell<bool>);

#[cfg(rest_probe)]
impl keys::Keys for Retire<'_> {
    fn element(&self, bytes: &[u8], plan: &lodestone_jq::Plan<'_>) -> u64 {
        if self.1.get() { return 0 }
        let word = self.0.element(bytes, plan);
        self.1.set(word == 0);
        word
    }
}

fn trial(query: &lodestone_jq::Query<'_>, input: lodestone_json::Value<'_>,
    limits: lodestone_jq::Limits, stop: &mut impl FnMut() -> bool
) -> Result<bool, lodestone_jq::Error> {
    let Some(plan) = query.lower() else {
        return query.any_truthy(input, limits, stop);
    };
    let Some(_direct) = native::Direct::new(&plan) else {
        return query.any_truthy(input, limits, stop);
    };
    #[cfg(flat_probe)]
    let kernel = keys::Hybrid::<_,128>(&flat::Flat);
    #[cfg(short_probe)]
    let kernel = keys::Hybrid::<_,128>(&_direct);
    #[cfg(wide_probe)]
    let kernel = keys::Hybrid::<_,4096>(&_direct);
    #[cfg(shared_probe)]
    let kernel = keys::Hybrid::<_,128,true>(&_direct);
    #[cfg(rust_probe)]
    let kernel = keys::Hybrid::<_,128,true>(&flat::Flat);
    #[cfg(rest_probe)]
    let once = Retire(&_direct, std::cell::Cell::new(false));
    #[cfg(rest_probe)]
    let kernel = keys::Hybrid::<_,128,true>(&once);
    let mut run = fused::Fused::new(&plan, &kernel, input, limits);
    while let Some(item) = run.pull(&mut *stop)? {
        if !matches!(item.raw(), b"null" | b"false") {
            return Ok(true);
        }
    }
    Ok(false)
}
RS
file=src/pager/records/filtered.rs
grep -q 'query.any_truthy(input,' "$file"
sed 's/query\.any_truthy(input,/crate::trial(query, input,/' "$file" > filtered.rs
mv filtered.rs "$file"
for name in rust shared rest flat short wide; do
    cargo rustc --locked --offline --release -j1 --bin qat -- \
        --cfg native --cfg "$name"_probe -L "native=$out" -l static=element \
        --check-cfg 'cfg(native,heap_peak,flat_probe,short_probe,wide_probe,shared_probe,rust_probe,rest_probe)'
    cp target/release/qat "$name"
done
