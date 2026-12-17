import { CAR_COLORS } from "./render";

const hex = (c: number) => `#${c.toString(16).padStart(6, "0")}`;

/** Timer, scoreboard and the three nearest-flag arrows. */
export function createHud(names: string[], initiallyMuted = false) {
  const el = document.createElement("div");
  el.className = "hud";
  el.innerHTML = `
    <div class="timer"></div>
    <div class="muted" hidden>🔇 M</div>
    <div class="arrows">${[0, 1, 2].map(() => `<div class="arrow"><i>▲</i><span></span></div>`).join("")}</div>
    <ol class="board">${names.map((n, i) => `<li style="--c:${hex(CAR_COLORS[i])}"><span>${n}</span><b>0</b></li>`).join("")}</ol>`;
  document.body.appendChild(el);
  const timer = el.querySelector<HTMLDivElement>(".timer")!;
  const arrows = [...el.querySelectorAll<HTMLDivElement>(".arrow")];
  if (initiallyMuted) el.querySelector<HTMLElement>(".muted")!.hidden = false;
  const scoreEls = [...el.querySelectorAll<HTMLElement>(".board b")];

  return {
    update(timeLeft: number, scores: ArrayLike<number>, nearest: ArrayLike<number>, player: { x: number; z: number }, camYaw: number) {
      const secs = Math.ceil(timeLeft);
      timer.textContent = `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}`;
      timer.classList.toggle("low", secs <= 20);
      scoreEls.forEach((b, i) => (b.textContent = String(scores[i])));
      const fx = Math.sin(camYaw), fz = Math.cos(camYaw);
      const rx = -fz, rz = fx;
      arrows.forEach((a, i) => {
        if (i * 2 + 1 >= nearest.length) {
          a.style.visibility = "hidden";
          return;
        }
        a.style.visibility = "visible";
        const dx = nearest[i * 2] - player.x, dz = nearest[i * 2 + 1] - player.z;
        const ang = Math.atan2(dx * rx + dz * rz, dx * fx + dz * fz);
        a.querySelector("i")!.style.transform = `rotate(${ang}rad)`;
        a.querySelector("span")!.textContent = `${Math.round(Math.hypot(dx, dz))} m`;
      });
    },
    /** Shows or hides the muted badge. */
    setMuted(on: boolean) {
      el.querySelector<HTMLElement>(".muted")!.hidden = !on;
    },
    remove() {
      el.remove();
    },
  };
}
