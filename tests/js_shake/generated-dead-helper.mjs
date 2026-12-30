const $ObjectFreeze = Object.freeze;
function $vtable(t) {
  return $ObjectFreeze(t);
}
function $deadRuntime() {
  return 9;
}

// --- runtime ready ---
const $h0 = $vtable({ __proto__: null, m_x: $f_dead });
function $f_dead() {
  return $deadRuntime();
}
