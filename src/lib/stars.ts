import { watchBackdrop } from "./backdrops.ts";

const STAR_COUNT = 170;
/** A shooting star passes every few seconds, sometimes in groups of two or three. */
const SHOOTING_PAUSE_MS: [number, number] = [2500, 9000];
const SHOOTING_SPEED: [number, number] = [220, 1300];
const SHOOTING_GROUP_CHANCE = 0.25;
/** Down and left, about 30 degrees below the horizon. */
const SHOOTING_ANGLE = Math.PI * 0.83;

interface ShootingStar {
  x: number;
  y: number;
  speed: number;
  angle: number;
  length: number;
}

function between([min, max]: [number, number]): number {
  return min + Math.random() * (max - min);
}

interface Star {
  x: number;
  y: number;
  size: number;
  phase: number;
  speed: number;
}

/**
 * Draws twinkling stars and the occasional shooting star. Returns a function to stop the animation.
 */
export function drawStars(canvas: HTMLCanvasElement): () => void {
  const context = canvas.getContext("2d");
  if (!context) {
    return () => {};
  }
  const stars: Star[] = Array.from({ length: STAR_COUNT }, () => ({
    x: Math.random(),
    y: Math.random(),
    size: Math.random() ** 3 * 1.6 + 0.4,
    phase: Math.random() * Math.PI * 2,
    speed: Math.random() * 0.0012 + 0.0004,
  }));
  let shooting: ShootingStar[] = [];
  let nextShooting = between(SHOOTING_PAUSE_MS);
  let lastFrame = 0;
  let color = "";

  const resize = () => {
    const ratio = Math.min(devicePixelRatio || 1, 1.5);
    canvas.width = canvas.clientWidth * ratio;
    canvas.height = canvas.clientHeight * ratio;
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
  };
  const draw = (now: number, restyle: boolean) => {
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    if (restyle) {
      color = getComputedStyle(canvas).color;
    }
    context.clearRect(0, 0, width, height);
    context.fillStyle = color;
    for (const star of stars) {
      context.globalAlpha = 0.35 + 0.65 * Math.abs(Math.sin(star.phase + now * star.speed));
      context.beginPath();
      context.arc(star.x * width, star.y * height, star.size, 0, Math.PI * 2);
      context.fill();
    }

    if (now >= nextShooting) {
      const count = Math.random() < SHOOTING_GROUP_CHANCE ? 2 + Math.round(Math.random()) : 1;
      for (let i = 0; i < count; i++) {
        shooting.push(launchShootingStar(width, height));
      }
      nextShooting = now + between(SHOOTING_PAUSE_MS);
    }
    // Don't let stars jump ahead after a long pause while the window was hidden.
    const seconds = Math.min(now - lastFrame, 100) / 1000;
    lastFrame = now;
    context.lineWidth = 1.6;
    context.lineCap = "round";
    for (const star of shooting) {
      star.x += Math.cos(star.angle) * star.speed * seconds;
      star.y += Math.sin(star.angle) * star.speed * seconds;
      const tailX = star.x - Math.cos(star.angle) * star.length;
      const tailY = star.y - Math.sin(star.angle) * star.length;
      const trail = context.createLinearGradient(star.x, star.y, tailX, tailY);
      trail.addColorStop(0, color);
      trail.addColorStop(1, "transparent");
      context.globalAlpha = 1;
      context.strokeStyle = trail;
      context.beginPath();
      context.moveTo(star.x, star.y);
      context.lineTo(tailX, tailY);
      context.stroke();
    }
    shooting = shooting.filter((star) => star.x > -star.length && star.y < height + star.length);
    context.globalAlpha = 1;
  };
  return watchBackdrop(canvas, resize, draw);
}

/** Start just beyond the top or right edge so the star flies into view. */
function launchShootingStar(width: number, height: number): ShootingStar {
  const speed = between(SHOOTING_SPEED);
  const length = 60 + speed * 0.12;
  const angle = SHOOTING_ANGLE + (Math.random() - 0.5) * 0.2;
  const fromTop = Math.random() < width / (width + height);
  return {
    x: fromTop ? between([width * 0.25, width + length]) : width + length,
    y: fromTop ? -length : between([-length, height * 0.5]),
    speed,
    angle,
    length,
  };
}
