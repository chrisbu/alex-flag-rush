const START = 0.7;
const LINES = 40;

/** 0 below 70% of top speed, rising linearly to 1 at top speed. */
export function speedLineIntensity(speed: number, topSpeed: number): number {
  return Math.min(1, Math.max(0, (Math.abs(speed) / topSpeed - START) / (1 - START)));
}

/** Full-screen canvas of radial streaks that thicken with speed. */
export function createSpeedLines() {
  const canvas = document.createElement("canvas");
  canvas.className = "speedlines";
  document.body.appendChild(canvas);
  const g = canvas.getContext("2d")!;

  /** Matches the canvas backing store to the window and device pixel ratio. */
  function resize() {
    canvas.width = Math.round(innerWidth * devicePixelRatio);
    canvas.height = Math.round(innerHeight * devicePixelRatio);
  }
  resize();
  addEventListener("resize", resize);

  return {
    update(intensity: number) {
      g.clearRect(0, 0, canvas.width, canvas.height);
      if (intensity <= 0) return;
      const cx = canvas.width / 2, cy = canvas.height / 2;
      const outer = Math.hypot(cx, cy);
      g.lineCap = "round";
      for (let i = 0; i < LINES; i++) {
        const a = Math.random() * Math.PI * 2;
        const inner = outer * (0.75 - 0.3 * intensity * Math.random());
        g.strokeStyle = `rgba(255,255,255,${(0.12 + 0.4 * intensity * Math.random()).toFixed(3)})`;
        g.lineWidth = (1 + 2.5 * Math.random()) * devicePixelRatio;
        g.beginPath();
        g.moveTo(cx + Math.cos(a) * outer, cy + Math.sin(a) * outer);
        g.lineTo(cx + Math.cos(a) * inner, cy + Math.sin(a) * inner);
        g.stroke();
      }
    },
    resize,
    dispose() {
      removeEventListener("resize", resize);
      canvas.remove();
    },
  };
}
