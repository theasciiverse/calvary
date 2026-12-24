// The heading in the game's own block letters, amber from light to dark.
{
  const L = {
    C: [" ####", "#    ", "#    ", "#    ", " ####"], A: [" ### ", "#   #", "#####", "#   #", "#   #"],
    L: ["#    ", "#    ", "#    ", "#    ", "#####"], V: ["#   #", "#   #", "#   #", " # # ", "  #  "],
    R: ["#### ", "#   #", "#### ", "#  # ", "#   #"], Y: ["#   #", " # # ", "  #  ", "  #  ", "  #  "],
  };
  const shades = ["#ffd27a", "#ffc04d", "#ffb02e", "#e0922a", "#b87420"];
  const box = document.getElementById("title");
  for (let y = 0; y < 5; y++) {
    for (const c of [..."CALVARY"].map(l => L[l][y]).join(" ")) {
      const i = document.createElement("i");
      if (c === "#") i.style.background = shades[y];
      box.append(i);
    }
  }
}

const still = matchMedia("(prefers-reduced-motion: reduce)").matches;

// The title screen's globe: NASA's Blue Marble on a sphere, in big pixels,
// with Golgotha (31.8 N, 35.2 E) marked.
{
  const cv = document.getElementById("globe"), cx = cv.getContext("2d");
  const N = cv.width, R = N * 0.46, map = new Image();
  map.onload = () => {
    const t = document.createElement("canvas");
    t.width = map.width; t.height = map.height;
    const tx = t.getContext("2d");
    tx.drawImage(map, 0, 0);
    const src = tx.getImageData(0, 0, t.width, t.height).data, out = cx.createImageData(N, N);
    const tilt = 0.45, st = Math.sin(tilt), ct = Math.cos(tilt);
    const draw = lon0 => {
      for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) {
        const k = (j * N + i) * 4, x = (i + 0.5 - N / 2) / R, y = (N / 2 - j - 0.5) / R, d = x * x + y * y;
        if (d > 1) { out.data[k + 3] = 0; continue; }
        const z = Math.sqrt(1 - d), up = y * ct + z * st, away = z * ct - y * st;
        const lat = Math.asin(up), lon = Math.atan2(x, away) + lon0;
        const u = ((lon / (2 * Math.PI) + 0.5) % 1 + 1) % 1, v = 0.5 - lat / Math.PI;
        const s = ((Math.min(t.height - 1, v * t.height | 0)) * t.width + (u * t.width | 0)) * 4;
        const lit = 0.12 + 0.88 * Math.max(0, x * -0.5 + y * 0.45 + z * 0.74);
        for (let c = 0; c < 3; c++) out.data[k + c] = src[s + c] * lit;
        out.data[k + 3] = 255;
      }
      cx.putImageData(out, 0, 0);
      const a = 0.555, o = 0.614 - lon0, z = Math.cos(a) * Math.cos(o);
      const px = Math.cos(a) * Math.sin(o), py = Math.sin(a) * ct - z * st, front = z * ct + Math.sin(a) * st;
      if (front > 0) { cx.fillStyle = "#ff5a2a"; cx.fillRect(Math.round(N / 2 + px * R) - 1, Math.round(N / 2 - py * R) - 1, 3, 3); }
    };
    let last = 0;
    const tick = now => {
      if (now - last > 80 && scrollY < innerHeight) { draw(0.35 + now / 16000); last = now; }
      requestAnimationFrame(tick);
    };
    draw(0.35);
    if (!still) requestAnimationFrame(tick);
  };
  map.src = "img/earth.jpg";
}

// The trailer: a terminal recording, kept packed (2.7 MB instead of 16) and
// unpacked here. If anything fails, the picture stays.
(async () => {
  const box = document.getElementById("trailer");
  const res = await fetch("trailer.cast.gz");
  if (!res.ok) return;
  const text = await new Response(res.body.pipeThrough(new DecompressionStream("gzip"))).text();
  await document.fonts.load('16px "Iosevka Term AV"');
  box.textContent = "";
  box.classList.add("on");
  AsciinemaPlayer.create({ data: text }, box, {
    autoPlay: !still, loop: true, poster: "npt:35", fit: "width", controls: "auto", theme: "calvary",
    terminalFontFamily: '"Iosevka Term AV", monospace', terminalLineHeight: 1.2,
  });
})().catch(e => console.error("trailer:", e));
