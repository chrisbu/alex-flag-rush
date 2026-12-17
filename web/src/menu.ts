export type StatValues = { speed: number; cornering: number; grip: number };
type Key = keyof StatValues;

const ORDER: Key[] = ["speed", "cornering", "grip"];
const BUDGET = 15;
const MIN = 1;
const MAX = 10;
const U32_MAX = 4294967295;

/** Sets `key` to `value` (clamped) and moves points one at a time to or from the other stats so the total stays 15. */
export function rebalance(s: StatValues, key: Key, value: number): StatValues {
  const others = ORDER.filter((k) => k !== key);
  const out = { ...s };
  const otherMax = BUDGET - (others.length * MIN);
  out[key] = Math.min(Math.max(Math.round(value), MIN), Math.min(MAX, otherMax));
  let diff = ORDER.reduce((a, k) => a + out[k], 0) - BUDGET;
  while (diff > 0) {
    const k = others.filter((o) => out[o] > MIN).reduce((a, b) => (out[b] > out[a] ? b : a));
    out[k]--;
    diff--;
  }
  while (diff < 0) {
    const k = others.filter((o) => out[o] < MAX).reduce((a, b) => (out[b] < out[a] ? b : a));
    out[k]++;
    diff++;
  }
  return out;
}

/** Parses a non-negative u32 seed, or null when the text is not one. */
export function parseSeed(text: string): number | null {
  if (!/^\d+$/.test(text.trim())) return null;
  const n = Number(text.trim());
  return n <= U32_MAX ? n : null;
}

function randomSeed(): number {
  return (Math.random() * (U32_MAX + 1)) >>> 0;
}

function overlay(html: string): HTMLDivElement {
  document.querySelector(".screen")?.remove();
  const el = document.createElement("div");
  el.className = "screen";
  el.innerHTML = html;
  document.body.appendChild(el);
  return el;
}

/** Shows the start screen; calls `onStart` with the chosen seed and stats, and `onStats` on load and every stat change. */
export function showStart(onStart: (seed: number, s: StatValues) => void, initial?: { seed: number; stats: StatValues }, onStats?: (s: StatValues) => void) {
  let stats: StatValues = initial?.stats ?? { speed: 5, cornering: 5, grip: 5 };
  const el = overlay(`
    <h1>FLAG RUSH</h1>
    <p class="tag">Grab the most flags before the clock hits 0:00. WASD / arrow keys to drive.</p>
    <div class="garage">
      <div class="stats">
        ${ORDER.map((k) => `<label><span>${k}</span><input type="range" min="1" max="10" step="1" data-k="${k}"><b data-v="${k}"></b></label>`).join("")}
        <p class="hint">15 points to share between the three.</p>
      </div>
      <div class="preview"><span class="body-name"></span></div>
    </div>
    <div class="seed"><span>Map seed</span><input type="text" inputmode="numeric" class="seed-in"><button class="dice" title="Random map">🎲</button></div>
    <button class="go">START</button>
  `);
  const sliders = [...el.querySelectorAll<HTMLInputElement>("input[type=range]")];
  const seedIn = el.querySelector<HTMLInputElement>(".seed-in")!;
  seedIn.value = String(initial?.seed ?? randomSeed());
  const sync = () => {
    for (const s of sliders) {
      const k = s.dataset.k as Key;
      s.value = String(stats[k]);
      el.querySelector(`[data-v=${k}]`)!.textContent = String(stats[k]);
    }
  };
  for (const s of sliders) s.addEventListener("input", () => {
    stats = rebalance(stats, s.dataset.k as Key, Number(s.value));
    sync();
    onStats?.(stats);
  });
  sync();
  onStats?.(stats);
  el.querySelector(".dice")!.addEventListener("click", () => (seedIn.value = String(randomSeed())));
  el.querySelector(".go")!.addEventListener("click", () => {
    const seed = parseSeed(seedIn.value) ?? randomSeed();
    el.remove();
    onStart(seed, stats);
  });
}

/** Shows final scores and the winner(s). */
export function showEnd(scores: number[], winners: number[], names: string[], onAgain: () => void) {
  const title = winners.length > 1 ? "IT'S A TIE!" : winners[0] === 0 ? "YOU WIN!" : `${names[winners[0]]} WINS`;
  const rows = scores
    .map((s, i) => ({ s, i }))
    .sort((a, b) => b.s - a.s)
    .map(({ s, i }) => `<li class="${winners.includes(i) ? "win" : ""}"><span>${names[i]}</span><b>${s}</b></li>`)
    .join("");
  const el = overlay(`<h1>${title}</h1><ol class="final">${rows}</ol><button class="go">PLAY AGAIN</button>`);
  el.querySelector(".go")!.addEventListener("click", () => {
    el.remove();
    onAgain();
  });
}
