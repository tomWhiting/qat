# Example adversarial review of a byte preservation claim

Review adversarial

Find the smallest input that disproves byte preservation.

Worker report · Independent acceptance pending

**Open** · V1, V2, V3, V4

**Findings** · V1, V2, V3, V4

**Target** · The byte preservation note in the exhibit.

## Context

**Fictional exhibit**

Example exhibit research note. It claims redirected output matches the input byte for byte. It was checked with two ASCII files that end in a newline.

**Claims**

Redirected output matches the input byte for byte.

## Challenges

What would falsify this claim? Describe the smallest case and what you established.

### V1 · Reviewed? No

> Check the claim against a file with CRLF line endings.

No CRLF input was tried. The claim is unsupported here, not shown false.

**Finding** · Exhibit research note — Add a CRLF file and compare output bytes with input bytes.

- *Supplied* · Exhibit research note, second sentence — It was checked with two ASCII files that end in a newline.

### V2 · Reviewed? No

> Check the claim against a file with invalid UTF-8.

Both inputs were ASCII. No invalid byte sequence was tried.

**Finding** · Exhibit research note — Add a file with invalid UTF-8 sequences and compare bytes.

- *Supplied* · Exhibit research note, second sentence — It was checked with two ASCII files that end in a newline.

### V3 · Reviewed? No

> Check the claim against a file with no final newline.

Both inputs end in a newline. A missing final newline is a gap, not a shown failure.

**Finding** · Exhibit research note — Add a file whose last byte is not a newline and compare bytes.

- *Supplied* · Exhibit research note, second sentence — It was checked with two ASCII files that end in a newline.

### V4 · Reviewed? No

> Check the claim against an empty file.

Both inputs had content. Zero bytes in and zero bytes out was not tried.

**Finding** · Exhibit research note — Add an empty file and confirm the output is empty.

- *Supplied* · Exhibit research note, second sentence — It was checked with two ASCII files that end in a newline.
