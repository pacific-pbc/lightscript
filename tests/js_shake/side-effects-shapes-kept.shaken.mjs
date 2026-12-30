function $T() {}
$ObjectSetPrototypeOf($T.prototype, null);
const $x = new $Uint8ArrayCtor(2);
$x[0] = 1;
function $tick() {}
$ObjectDefineProperty($tick, "n", { value: 1 });
let $b = 0;
$b = 2;
let $c = 0;
$ObjectFreeze($c);

// --- runtime ready ---
$T; $x; $tick; $c;
