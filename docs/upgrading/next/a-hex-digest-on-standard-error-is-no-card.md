---
kind: behaviour
fix: none
pr: 14174
---

# A hex digest on standard error is no longer redacted as a card number

1. Scrub-on-write's card pattern no longer matches 13 to 19 digits run
   together inside a word of 40 or more hex characters (0-9, a-f, A-F),
   such as a git sha or a sha256. A program that writes a sha256 whose
   digits include such a run to standard error now writes it whole,
   where it wrote `...ab(secret: card)a196...`. lib/scrub's `find` and
   `text` give the same.
2. A card number in groups of 4, or glued to a hex word shorter than 40
   characters, is redacted as before. No source change is needed.

## Behaviour change

Standard error keeps a hex digest of 40 or more characters whole where a
run of its digits passed the card check, on native and on node, and
lib/scrub's `find` no longer reports it as a card.

Not loud: ☑️ lul-e2eflake: the change is in the text a running program
writes, which no compile error can see. `a_hex_digest_is_no_card_on_standard_error`
in tests/secret_scan.rs and lib/scrub's look-alikes hold it.
