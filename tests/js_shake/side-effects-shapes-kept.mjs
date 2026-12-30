function $T() {}
// shake: with $T
$ObjectSetPrototypeOf($T.prototype, null);
const $x = new $Uint8ArrayCtor(2);
// shake: with $x
$x[0] = 1;
function $tick() {}
// shake: with $tick
$ObjectDefineProperty($tick, "n", { value: 1 });
let $b = 0;
// shake: with $b $Typo
$b = 2;
let $c = 0;
// shake: with $c
// a prose line between the marker and its statement
$ObjectFreeze($c);

// --- runtime ready ---
$T; $x; $tick; $c;
