const $a = 1;
// A run of comment lines that names Copyright is a notice.
//
// Copyright (c) Someone.
//   indented, with trailing spaces  
// The notice's last line.
function $f() {
  return $a;
}
// Copyright, alone after code: a notice too.

// --- runtime ready ---
$f();
