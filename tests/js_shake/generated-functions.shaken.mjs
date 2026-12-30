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
// A comment after a function left out stays.
function $f_one() { return $r3(); }
const $h0 = $vtable({ __proto__: null, m_x: $f_byTable });
function $f_byTable() {
  return "$f_byString";
}
function $f_byString() {
  return 0;
}
$run($f_kept, $h0);
