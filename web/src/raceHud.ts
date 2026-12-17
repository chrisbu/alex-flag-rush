const GO_SHOWN_MS = 1000;

/** Lap clock text, e.g. 1:05.32; dashes when there is no time yet. */
export function formatTime(s: number): string {
  if (!Number.isFinite(s) || s < 0) return "--:--.--";
  const cs = Math.floor(s * 100);
  const m = Math.floor(cs / 6000);
  const sec = Math.floor((cs % 6000) / 100);
  return `${m}:${String(sec).padStart(2, "0")}.${String(cs % 100).padStart(2, "0")}`;
}

/** Race position text for 0-based `pos`, e.g. P3/6. */
export function ordinal(pos: number, total: number): string {
  return `P${pos + 1}/${total}`;
}

/** Position, lap, lap clock, best lap, next-corner arrow and the start countdown. */
export function createRaceHud(initiallyMuted = false) {
  const el = document.createElement("div");
  el.className = "hud race-hud";
  el.innerHTML = `
    <div class="pos"></div>
    <div class="lap"></div>
    <div class="muted" hidden>🔇 M</div>
    <div class="clock"><b class="now"></b><span class="best"></span></div>
    <div class="arrow corner"><i>▲</i><span>NEXT</span></div>
    <div class="countdown"></div>`;
  document.body.appendChild(el);
  const q = <T extends HTMLElement>(s: string) => el.querySelector<T>(s)!;
  const [pos, lap, now, best, arrow, count] = [q(".pos"), q(".lap"), q(".now"), q(".best"), q(".corner i"), q(".countdown")];
  if (initiallyMuted) q(".muted").hidden = false;
  let goAt: number | null = null;

  return {
    update(countdown: number, lapsDone: number, laps: number, lapTime: number, bestLap: number, place: number, total: number, cornerBearing: number) {
      pos.textContent = ordinal(place, total);
      lap.textContent = `LAP ${Math.min(lapsDone + 1, laps)}/${laps}`;
      now.textContent = formatTime(lapTime);
      best.textContent = `BEST ${formatTime(bestLap)}`;
      arrow.style.transform = `rotate(${cornerBearing}rad)`;
      if (countdown > 0) {
        goAt = null;
        count.textContent = String(Math.ceil(countdown));
      } else {
        goAt ??= performance.now();
        count.textContent = performance.now() - goAt < GO_SHOWN_MS ? "GO!" : "";
      }
    },
    /** Shows or hides the muted badge. */
    setMuted(on: boolean) {
      q(".muted").hidden = !on;
    },
    remove() {
      el.remove();
    },
  };
}
