const $NoProto = {};
$Missing.prototype = $NoProto;
$ObjectFreeze($Missing);
$ObjectFreeze($NoProto);

// --- runtime ready ---
$run();
