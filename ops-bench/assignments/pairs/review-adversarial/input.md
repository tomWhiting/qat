# Example adversarial review of a byte preservation claim

Review adversarial

Find the smallest input that disproves byte preservation.

**Target** · The byte preservation note in the exhibit.

## Context

**Fictional exhibit**

Example exhibit research note. It claims redirected output matches the input byte for byte. It was checked with two ASCII files that end in a newline.

**Claims**

Redirected output matches the input byte for byte.

## Challenges

What would falsify this claim? Describe the smallest case and what you established.

### V1

> Check the claim against a file with CRLF line endings.

### V2

> Check the claim against a file with invalid UTF-8.

### V3

> Check the claim against a file with no final newline.

### V4

> Check the claim against an empty file.
