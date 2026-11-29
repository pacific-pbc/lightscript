function $r1() {
  return 1;
}

// --- runtime ready ---
// Step 6's guard keeps each statement below that is not exactly one whole
// function declaration, and what it names: only the last function goes.
function $f_one() { return $r1(); }
function $f_default(a = {}) {
  return a;
}
function $f_pattern({ a }) {
  return a;
}
function $f_two() {
  return 1;
} function $f_three() {
  return 2;
}
function $f_indented() {
  return 1;
  }
function $f_semicolon() {
  return 1;
};
function $f_trailing() {
  return 1;
}
  $f_after();
function $f_brace()
{
  return 1;
}
function $f_codeAfterBrace() { const a = 1;
  return a;
}
function $f_flush() {
$f_atColumn0();
}
function $f_dip() {
  a();
  }; $f_dipped(); {
}
function $f_text() {
  return `a
${1}
b`;
}
const $f_expression = function () {
  return 1;
};
class $f_class {
}
function $f_gone() {
  return 2;
}
$run();
