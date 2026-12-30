function $deadRuntime() {
  return 9;
}

// --- runtime ready ---
const $h0 = $vtable({ __proto__: null, $c: "a\"b", m_x: $h8 });
function $h8() {
  return $deadRuntime();
}
const $h1 = $vtable({ __proto__: null, $c: "a\"b", m_x: $h7 });
function $h7() {
  return 1;
}
$use($h1);
