// SVG geometry: the check of a path's `d` and a polygon's or polyline's
// `points`, which may be far longer than any other attribute's value (a map
// tile's compound polygon), carried after the page's own code only when it
// references `ui.svgAttr`, the only builder of those two attributes
// (jsgen-runtime-dom.js declares `$kRun`, the check of an SVG attribute's
// value, as `$mValueProblem`; this sets it to `$kAttrProblem` in its place, and
// any other attribute is still checked up to 1024 bytes). Without it a `d` or
// `points` over 1024 bytes is refused as any SVG attribute is.
// The problem with a path's `d` (`path` true) or a polygon's or polyline's
// `points`, or "": up to 262144 long, of digits, `+ , - .`, e, E, space, tab
// and newline (no carriage return or form feed), and for `d` the path commands
// (lib/ui's geometryProblem). So no parenthesis, quote, backslash or comment.
function $kProblem(v, path) {
  if (v === "") return "is empty; leave the attribute out instead";
  for (let i = 0; i < v.length; i++) {
    const c = $mCodeAt(v, i);
    // Digits, `+ , - .` (43 to 46), e and E, space, tab and newline.
    if ($mIsDigit(c) || (c > 42 && c < 47) || (c | 32) === 101 || c === 32 || c === 9 || c === 10) continue;
    // The bits of a, c, h, l, m, q, s, t, v and z, counted from a.
    if (path && $mIsLetter(c) && (36509829 >> ((c | 32) - 97)) & 1) continue;
    return "holds a character SVG geometry may not";
  }
  return v.length > 262144 ? "is longer than 262144 bytes" : "";
}
// The membrane's check of an SVG attribute's value (`$kRun`): for a path's `d`
// and a polygon's or polyline's `points` the problem above, else
// `$mValueProblem`'s (up to 1024 bytes). The problem or "", without the name.
function $kAttrProblem(value, svg, tag, name) {
  if (!(name === "d" ? tag === "path" : name === "points" && (tag === "polygon" || tag === "polyline"))) {
    return $mValueProblem(value, svg);
  }
  return $kProblem(value, name === "d");
}

$kRun = $kAttrProblem;
