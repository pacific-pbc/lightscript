$boot();
class $Kept {}
const $proto = $Kept.prototype;
// shake: with $Kept
delete $proto.constructor;
class $Gone {}
const $goneProto = $Gone.prototype;
// shake: with $Gone
delete $goneProto.constructor;

// --- runtime ready ---
$run();
