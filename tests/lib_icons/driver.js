// Plays tests/lib_icons.rs's Chrome check of lsc/icons: a classic script
// of the page's own, which runs before the module and waits for the view
// on the page's clock (virtual time under `--virtual-time-budget`). For
// each case it draws two images on a canvas, the `svg` the membrane
// mounted and lucide's own file with the same size and stroke width, and
// compares every byte of their pixels. Each case writes one line to
// `#report`, `<case>: ok` or what differed, and the last line is `done`.
(() => {
  const CASES = __CASES__;
  const report = document.getElementById("report");
  const lines = [];
  const say = (line) => {
    lines.push(line);
    report.textContent = lines.join("\n");
  };
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const mounted = (id) => {
    const holder = document.getElementById("lsc-app-" + id);
    return holder === null ? null : holder.querySelector("svg");
  };
  // lucide's file with its size and stroke width set on its `svg`, as
  // lucide-react and `icons.draw` set them.
  const adjust = (svg, size, stroke) => {
    const end = svg.indexOf(">");
    const head = svg
      .slice(0, end)
      .replace('width="24"', 'width="' + size + '"')
      .replace('height="24"', 'height="' + size + '"')
      .replace('stroke-width="2"', 'stroke-width="' + stroke + '"');
    return head + svg.slice(end);
  };
  // The RGBA bytes of `svg`, an SVG document's text, drawn `size` pixels
  // square on a canvas, through an image as a page draws an `img`.
  const pixels = async (svg, size) => {
    const url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
    try {
      const img = new Image(size, size);
      img.src = url;
      await img.decode();
      const canvas = document.createElement("canvas");
      canvas.width = size;
      canvas.height = size;
      const context = canvas.getContext("2d");
      context.drawImage(img, 0, 0, size, size);
      return context.getImageData(0, 0, size, size).data;
    } finally {
      URL.revokeObjectURL(url);
    }
  };
  const differing = (a, b) => {
    if (a.length !== b.length) return Math.max(a.length, b.length);
    let n = 0;
    for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) n++;
    return n;
  };
  // How many pixels are not transparent: two blank images match.
  const inked = (a) => {
    let n = 0;
    for (let i = 3; i < a.length; i += 4) if (a[i] !== 0) n++;
    return n;
  };
  const ours = (c) => pixels(new XMLSerializer().serializeToString(mounted(c.id)), c.size);
  (async () => {
    try {
      for (let waited = 0; waited < 5000 && mounted(CASES[CASES.length - 1].id) === null; waited += 10) {
        await sleep(10);
      }
      for (const c of CASES) {
        const name = c.id + " (" + c.file + " at " + c.size + ", stroke " + c.stroke + ")";
        const svg = mounted(c.id);
        if (svg === null) {
          say(name + ": never mounted");
          continue;
        }
        if (svg.namespaceURI !== "http://www.w3.org/2000/svg") {
          say(name + ": mounted in " + svg.namespaceURI);
          continue;
        }
        const drawn = await ours(c);
        const file = await pixels(adjust(c.svg, c.size, c.stroke), c.size);
        const bytes = differing(drawn, file);
        const ink = inked(file);
        say(name + ": " + (bytes === 0 && ink > 0 ? "ok" : bytes + " bytes differ, " + ink + " pixels inked"));
      }
      // Controls: the comparison tells another icon, and another stroke
      // width, from the one drawn.
      const first = CASES[0];
      const other = CASES.find((c) => c.file !== first.file && c.size === first.size);
      const another = await pixels(adjust(other.svg, first.size, first.stroke), first.size);
      const thicker = await pixels(adjust(first.svg, first.size, "3"), first.size);
      const drawn = await ours(first);
      say("control, another icon: " + (differing(drawn, another) > 0 ? "ok" : "matched " + other.file));
      say("control, another stroke: " + (differing(drawn, thicker) > 0 ? "ok" : "matched stroke 3"));
    } catch (e) {
      say("error: " + e);
    }
    say("done");
  })();
})();
