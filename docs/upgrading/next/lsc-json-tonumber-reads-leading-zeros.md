---
kind: behaviour
fix: none
pr: 36051
---

# `lsc json`'s `tonumber` reads a leading `+` and leading zeros, as jq does

1. What changed. `tonumber` in `lsc json` programs now reads a string with
   a leading `+` before a digit or a point and digit, or with leading
   zeros in its integer part, as jq 1.7 does: `"+5"` is 5, `"+.5"` is
   0.5, `"007"` is 7, `"-03"` is -3, `"00"` is 0 and `"-00"` is -0.
   Before, each was refused with "Invalid numeric literal". A program that
   reads a zero-padded field, such as the hours of a `+05:30` time offset,
   now gets the number jq gets. `"+-5"`, `"+."` and other strings that
   aren't numbers are still refused.
2. What to do. Nothing, unless a program relied on the refusal: a
   `try (tonumber) catch ...` around such a string now takes the number.

## Behaviour change

`lsc json`'s `tonumber` returns a number for `"+5"`, `"+.5"`, `"007"`,
`"-03"` and `"00"`, where it raised "Invalid numeric literal" (point 1
above).

Not loud: ☑️ (the LightScript lead's call, Nov 29) whether a program feeds
`tonumber` a zero-padded or `+` string is decided at run time, which no
compile error can see; such a string now reads as jq reads it
(`lib/jsonpath/tests/main.lsc`, the eleven-string `tonumber` case).
