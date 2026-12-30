$boot();
class $Kept {}
const $proto = $Kept.prototype;
delete $proto.constructor;

// --- runtime ready ---
$Kept;
