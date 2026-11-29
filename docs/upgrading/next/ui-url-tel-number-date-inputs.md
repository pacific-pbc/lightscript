---
kind: new
fix: none
pr: 25867
---

# Link, phone, number and date inputs in lsc/ui

1. Five new builders make native input controls, each requiring its
   accessible label as input and emailInput do: urlInput (type url) and
   telInput (type tel) take the text-field labels, input_mode included;
   numberInput (type number), dateInput (type date) and dateTimeInput
   (type datetime-local) take timeInput's labels, step included.
   Existing builders keep their behaviour.
2. Link and phone fields take part in queued text-edit and first-paint
   preservation as text and email fields do. A link field's model
   baseline uses the browser's url whitespace sanitization, as an email
   field's does. A phone field's value is written as given, as a text
   field's is. Number, date and date-time fields are set like a time
   field: the membrane writes nothing when the value it would write is
   already there, so a browser that reports "" for a number it can't
   read keeps what the person typed when the model also holds "".
3. The type is a browser control, not a validator: applications still
   validate what they accept.

## Behaviour change

The UI renderer, ui.diff and the browser membrane now accept input
type=url, tel, number, date and datetime-local. A hand-built node or
patch using one of those values, which was refused before, now
succeeds. The refusal text for any other input type now lists the
accepted ones: ui.check's "an input's type is text, email, search, url,
tel, time, number, date, datetime-local, checkbox, radio or file", and
the membrane's the same list without file. Code that matched the old
refusal text must match the new one. Password and other unlisted input
types remain refused.

Not loud: ☑️ this is an additive, opt-in control API and runtime
attribute extension, as the email entry's was (a UI library's call); no
compile error can identify every hand-built string value or every match
on refusal text. Native/node parity and browser-membrane tests cover the
new accepted values and the new refusal text.
