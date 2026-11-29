---
kind: behaviour
fix: none
pr: 29720
---

# lsc/page's mount keeps values typed into date, number and time fields

When lsc/page mounts over a server's first paint, a value the user typed
before mount into a date, month, week, time, date-and-time or number
field now moves into the app's field with the same id, as text in
a text field always has. The app gets it as one record: an
input record where the field listens for input, and a change record
where it listens for change only (dateInput's `on_change`, for one). The
field the user was in keeps the focus.

A password field, a field whose autocomplete asks for a card, a
password, a one-time code or a passkey, a hidden or file field, a
checkbox or radio, and a range or color field (which shows a value
nobody typed) still keep nothing.

## Behaviour change

Before, such a value was lost at mount and the app's field showed what
its first list wrote. Now the typed value replaces what the first list
wrote into the field, as a text field's always has, and the app is told
it. A value the app's field would clean to another (text in a date
field, or a field of another type with the same id) is not carried: the
field shows what the first list wrote. A field with no autocomplete is
not a credential field to the membrane: draw a card, code or password
field with its autocomplete.

Not loud: ☑️ this is the browser membrane's runtime behaviour at mount;
no compile error can see what a user typed before a page's script ran.
The new record reaches the app through its existing handler for that
field, so an app that handles the field's input or change already
handles it.
