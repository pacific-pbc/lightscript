const $NoProto = {};
function $Task() {}
$Task.prototype = $NoProto;
$ObjectFreeze($Task.prototype);
const $table = new $Uint8ArrayCtor(4);
for (let i = 0; i < 4; i++) {
  $table[i] = i;
}
function $init() {
  $a = 1;
}
let $a = 0;
let $b = 0;
try {
  $init();
} catch (e) {
}
$Missing.prototype = $NoProto;
$ObjectFreeze($Missing);
$ObjectFreeze($NoProto);

// --- runtime ready ---
$Task; $table; $b;
