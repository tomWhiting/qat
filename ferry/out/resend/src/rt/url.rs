//! Percent-encoding with a caller-chosen literal set.
//!
//! Each SDK location (path segment, query key, query value) leaves a different
//! set of characters unescaped. Generated code passes the set observed for
//! that location, so no encoder is assumed here.

/// Characters `encodeURIComponent` leaves literal besides ASCII letters and
/// digits.
pub const URI_COMPONENT_SAFE: &str = "-_.!~*'()";

/// Appends `input` to `out`. ASCII letters, digits and the ASCII characters in
/// `safe` stay literal. With `space_as_plus` a space becomes `+`, whether or
/// not `safe` lists it. Every other byte of the UTF-8 form becomes `%XX` in
/// uppercase hex.
pub fn percent_encode(input: &str, safe: &str, space_as_plus: bool, out: &mut String) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for byte in input.bytes() {
        if byte == b' ' && space_as_plus {
            out.push('+');
        } else if byte.is_ascii_alphanumeric()
            || (byte.is_ascii() && safe.as_bytes().contains(&byte))
        {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0x0F)]));
        }
    }
}

/// Encodes as ECMAScript `encodeURIComponent` does for well-formed strings.
pub fn encode_uri_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    percent_encode(input, URI_COMPONENT_SAFE, false, &mut out);
    out
}
