---
kind: behaviour
fix: none
pr: 16828
---

# An id after a 4-digit group and a separator is no longer redacted as a card number

1. Scrub-on-write's card pattern, in its grouped form, no longer takes a
   fifth digit into a group once a separator was seen. A run such as
   `4929-5260181590838` (4 digits, a dash, then 13) that started like a
   card and passed the Luhn check was written as `(secret: card)`; it now
   stops at the group's 4 digits and is written whole. lib/scrub's `find`
   gives the same.
2. A card in groups of 4 (4-4-4-4, 4-4-4-3, 4-4-4-4-3) or run together is
   redacted as before. A card written as its first 4 digits, a separator and
   the rest run together (`4111 111111111111`) is not a standard grouping and
   is no longer redacted. No source change is needed.

## Behaviour change

Standard error keeps a 4-digit group, a separator and 5 or more digits whole
where the run passed the card check, on native and on node, and lib/scrub's
`find` no longer reports it as a card.

Not loud: ☑️ the maintainers' call: the change is in the text a running
program writes, which no compile error can see.
`an_id_after_a_four_digit_group_is_no_card_on_standard_error` in
tests/secret_scan.rs and lib/scrub's tests hold it.
