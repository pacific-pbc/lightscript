const $a = 1;
const $b = 2;
// `${}` inside a template inside `${}`: `$a` is named, `$b` is text.
const $t = `x ${`y ${$a} } $b z`} w`; // gone
function $f() {
  return `a ${`b ${`c ${$b}`}`}`;
}
const $u = `{ ${"}"} }`;

// --- runtime ready ---
$t;
