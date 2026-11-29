// About the file: no notice.
const $a = 1;
// A run of comment lines that names Copyright is a notice.
//
// Copyright (c) Someone.
//   indented, with trailing spaces  
// The notice's last line.

// Not a notice.
//
function $f() {
  return $a;
}
// Copyright, alone after code: a notice too.
const $g = 2;

// --- runtime ready ---
$f();
