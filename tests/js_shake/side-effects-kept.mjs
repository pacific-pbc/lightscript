const $NoProto = {};
function $Task() {}
$Task.prototype = $NoProto;
// shake: with $Task
$ObjectFreeze($Task.prototype);
function $Gone() {}
$Gone.prototype = $NoProto;
// shake: with $Gone
$ObjectFreeze($Gone.prototype);
const $table = new $Uint8ArrayCtor(4);
const $unused = new $Uint8ArrayCtor(4);
// shake: with $table
for (let i = 0; i < 4; i++) {
  $table[i] = i;
}
// shake: with $unused
for (let i = 0; i < 4; i++) {
  $unused[i] = i;
}
function $init() {
  $a = 1;
}
let $a = 0;
let $b = 0;
// shake: with $a $b
try {
  $init();
} catch (e) {
}
$Missing.prototype = $NoProto;
// shake: with $Missing
$ObjectFreeze($Missing);
$ObjectFreeze($NoProto);

// --- runtime ready ---
$Task; $table; $b;
