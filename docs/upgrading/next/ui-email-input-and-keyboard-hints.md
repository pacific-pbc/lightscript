---
kind: new
fix: none
pr: 13404
---

# Email inputs and keyboard hints in lsc/ui

1. The new emailInput builder creates an email control and requires its
   accessible label, like input and searchInput. Existing input builders
   keep their text-control behavior.
2. The optional input_mode label takes InputMode: .none, .text, .decimal,
   .numeric, .tel, .search, .email or .url. It is available on input,
   emailInput, searchInput and textarea. ui.inputMode(mode) makes the
   equivalent attribute.
3. Type, autocomplete and inputmode have separate meanings. The email
   type uses native browser email semantics; inputmode is a keyboard hint,
   not a validator. Applications still validate accepted data. Email
   fields participate in queued text-edit and first-paint preservation,
   using the browser's single-email whitespace sanitization for model
   baselines. The browser retains its own behavior where it exposes no
   selection-range API.

## Behaviour change

The UI renderer and browser membrane now accept input type=email and
the documented inputmode keywords on input and textarea. A hand-built
node or patch using those previously unsupported values now succeeds.
Password/file input types, credential-autofill tokens, unknown keywords
and inputmode on other tags remain refused.

Not loud: ☑️ this is an additive, opt-in control API and runtime attribute
extension; no compile error can identify every hand-built string value.
Native/node parity and browser-membrane tests cover the new accepted
values and unchanged rejection boundaries.
