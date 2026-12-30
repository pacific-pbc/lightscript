function $r1() {
  return 1;
}
function $r2() {
  return 2;
}
function $r3() {
  return 3;
}

// --- runtime ready ---
function $f_kept() {
  return $r2() + $f_inner();
}
function $f_inner() {
  return `a ${1}
b`;
}
function $f_gone() {
  return $r1();
}
// A comment after a function left out stays.
function $f_one() { return $r3(); }
async function* $f_far($v_a, ...$v_b) {
  yield $v_a;
}
const $h0 = $vtable({ __proto__: null, m_x: $f_byTable });
const $h1 = $vtable({ __proto__: null, m_dead: $f_deadMethod });
function $f_deadMethod() {
  return $r1();
}
function $f_byTable() {
  return "$f_byString";
}
function $f_byString() {
  return 0;
}
$run($f_kept, $h0);
