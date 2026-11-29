---
kind: new
fix: none
pr: 1040
---

# A struct field may have a default, and `json.decode` fills a missing field from it

A struct field may have a default, `port: int = 8080`: a literal that
leaves the field out takes it, `S()` builds a struct whose every field
has one, and `json.decode` gives a field missing from the text its
default: that is no `missing_field` problem in its `json.DecodeError`
(N30). A missing field with no default still is one, and every other
problem is still collected, a bad value in a defaulted field too. A `T |
null` field with a default is `null` where the text says `null`, and its
default where the text leaves it out. A default may build a struct whose
fields are given or have defaults, `tls: Tls = Tls()` or `w:
json.JsonWriter = json.JsonWriter()`. `lsc doc structs` has the rules.
