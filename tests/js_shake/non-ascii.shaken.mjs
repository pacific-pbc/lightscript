const $t = '𝔸 $u';
const $v = "日本";
const $w = `日 ${$v} 本`;

// --- runtime ready ---
// é in the generated code stays as it is.  
const α = $t + "ü" + $w;
print("😀", α);
