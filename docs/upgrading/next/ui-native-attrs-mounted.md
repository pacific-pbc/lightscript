---
kind: new
fix: none
pr: 29459
---

# Native field attributes and month fields in mounted pages

1. A mounted page (ui.diff, diffAt, diffAtMany, lsc/page) now takes what
   an earlier change gave a server's page and that holds no credential:
   - monthInput (type month);
   - min: and max: on numberInput, dateInput, monthInput, timeInput and
     dateTimeInput, each still written as that type writes a value;
   - pattern: on the one-line text inputs;
   - enter_key_hint: on the text fields, the pickers and textarea;
   - an autocomplete value of the HTML standard's autofill grammar that
     asks for no credential, such as "shipping postal-code" or
     "section-a work tel".
2. A mounted page still refuses passwordInput and an autocomplete that
   asks for a card (cc-*), a password (current-password, new-password), a
   one-time code (one-time-code) or a passkey (webauthn): what such a
   field holds would reach the app's loop. Those stay for a server's page, ui.html.
3. The browser membrane now reads autocomplete by the same grammar as
   ui.check: a value outside it, such as "card-number" or "email email",
   is refused there too, with the refusal "autocomplete is not an
   autofill value of the HTML standard, or asks for a card, a password, a
   one-time code or a passkey". When lsc/page mounts over a server's first
   paint, text typed into a field whose autocomplete is outside the
   grammar is dropped, as text in a credential field already was.
4. ui.check checks a node as a server's page does; a mounted page's own
   refusals, such as a password field, come from ui.diff.

## Behaviour change

The refusals "a month field is for a server's page, ..." and "<name> is
for a server's page, `ui.html`, until the membrane takes it" are gone: a
mounted page takes those now. The membrane's autocomplete refusal text
changed (item 3), and its input type refusal now lists month. Code that
matched the old texts must match the new ones.

Not loud: ☑️ these are render-time checks, as every lsc/ui attribute rule
is, and the membrane's refusal is a runtime check of a patch; no compile
error can see a computed autocomplete string or a patch list. The
autocomplete values in LightScript and three downstream projects
(Nov 26, 2026, a search of them) are all in the grammar, so no existing
page meets the membrane's new refusal.
