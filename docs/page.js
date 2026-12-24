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

// The film behind the title.
if (!still) document.getElementById("film").play().catch(() => {});

// The music: one track at a time, press again to stop.
{
  const audio = new Audio(), buttons = [...document.querySelectorAll("[data-track]")];
  const show = on => buttons.forEach(b => b.classList.toggle("on", b === on));
  audio.onended = () => show(null);
  for (const b of buttons) b.onclick = () => {
    if (b.classList.contains("on")) { audio.pause(); show(null); return; }
    audio.src = `music/${b.dataset.track}.mp3`;
    audio.play().then(() => show(b), () => show(null));
  };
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
