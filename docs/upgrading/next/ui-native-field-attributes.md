---
kind: new
fix: none
pr: 29248
---

# Native field attributes, month and password inputs in lsc/ui

1. On a server's page (ui.html), lsc/ui now draws:
   - min: and max: on numberInput, dateInput, monthInput, timeInput and
     dateTimeInput, each written as that type writes a value
     ("2026-11-30", "2026-11", "09:30", "2026-11-30T09:30", "-2.5");
   - pattern: on input, emailInput, searchInput, urlInput, telInput and
     passwordInput;
   - enter_key_hint:, which takes EnterKeyHint (.enter, .done, .go,
     .next, .previous, .search or .send), on the text fields, the pickers,
     passwordInput and textarea;
   - two new builders: monthInput (type month) and passwordInput (type
     password). passwordInput takes no value: a page never writes a
     password into its HTML.
2. autocomplete: now takes any value of the HTML standard's autofill
   grammar, in lowercase: on or off alone, or an optional section-<name>,
   shipping or billing, then a field name, or home, work, mobile, fax or
   pager and a contact field name, then webauthn. The card tokens (cc-name,
   cc-number, cc-exp, cc-csc and the rest), current-password,
   new-password, one-time-code and webauthn are allowed on a server's
   page. A field whose autocomplete asks for one of them takes no value.
3. A mounted page (ui.diff, diffAt, diffAtMany, lsc/page) refuses
   passwordInput and an autocomplete that asks for a card, a password, a
   one-time code or a passkey, as the browser membrane does: what a
   credential field holds never reaches the app's loop (a UI design
   decision). It now takes the rest of
   item 1 and the other autofill values (docs/upgrading/next/ui-native-attrs-mounted.md). When lsc/page mounts over a server's first paint, the
   membrane no longer carries text typed into a field whose autocomplete
   asks for a card, a password or a one-time code into the mounted page:
   it is dropped, not queued as an input record. So a sign-in or card
   form belongs on a server's page that does not mount: mounting the same
   view refuses that part of it, and what the user typed there is lost.
   A credential select selects no option either.

## Behaviour change

ui.check and ui.html now refuse an autocomplete value outside the HTML
standard's autofill grammar, which they accepted before as long as it was
lowercase tokens, such as "card-number" or "email email". The refusal
reads: autocomplete "<value>" is not an autofill value of the HTML
standard, in lowercase. The old refusal text for a card, password or
one-time-code token on a server's page is gone (those are accepted now);
in a mounted page the refusal reads: an autocomplete that asks for a card,
a password, a one-time code or a passkey is for a server's page, `ui.html`:
in a mounted page its value would reach the app's loop. The input type
refusal now lists month and password. Code that matched the old texts must
match the new ones.

Not loud: ☑️ the tightening is a render-time check, as every lsc/ui
attribute rule is, and no compile error can see a computed autocomplete
string. The autocomplete values in LightScript, our downstream
projects (Nov 26, 2026) are all in the grammar.
