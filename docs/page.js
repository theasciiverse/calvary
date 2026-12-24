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

// The trailer: the big button, and the link at the top, start it with sound.
// It and the music take turns.
{
  const reel = document.getElementById("reel"), roll = document.getElementById("roll");
  const play = () => reel.play().catch(() => {});
  roll.onclick = play;
  document.querySelectorAll('.pitch a[href="#trailer"]').forEach(a => a.addEventListener("click", play));
  reel.onplay = () => { roll.hidden = true; document.querySelector("[data-track].on")?.click(); };
  reel.onended = () => { roll.hidden = false; };
  document.querySelectorAll("[data-track]").forEach(b => b.addEventListener("click", () => reel.pause()));
}
