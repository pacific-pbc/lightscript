
// --- runtime ready ---
const $h0 = $vtable({ __proto__: null, $c: "Dead", g_x: (p) => p.x, g_y: (p) => $BigInt(p.y), g_z: (p) => p.t.g_z(p.v), m_x: $f_dead });
function $f_dead() {
  return 0;
}
var $h2v;
function $h2() {
  return $h2v;
}
var $f_deadConst$kept;
function $f_deadConst() {
  return $f_deadConst$kept;
}
const $h3 = $vtable({ __proto__: null, m_x: $f_live });
function $f_live() {
  return 1;
}
var $h4v;
function $h4() {
  return $h4v;
}
var $f_liveConst$kept;
function $f_liveConst() {
  return $f_liveConst$kept;
}
$use($h3, $h4, $f_liveConst);
