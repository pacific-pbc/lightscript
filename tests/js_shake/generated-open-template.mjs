function $r1() {
  return 1;
}
function $r2() {
  return 2;
}

// --- runtime ready ---
// The generated code's lex ends inside a template literal, which only a
// misread form can make, so step 6 leaves out no function, and what each
// names stays.
function $f_unreached() {
  return $r1();
}
const $a = `x
