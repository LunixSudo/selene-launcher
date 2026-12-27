import { motionEnabled } from "#lib/state/settings.svelte.ts";
import type { OnNavigate } from "$app/navigation";

const active = new WeakMap<HTMLElement, Animation[]>();
type PageExit = {
  ready: Promise<(() => void) | undefined>;
  latest: OnNavigate["complete"];
  skip: () => void;
};
const exits = new WeakMap<HTMLElement, PageExit>();
const panelReady = 0.62;
const contentStart = 0.35;

function changesPage(from: URL, to: URL) {
  return (
    from.pathname !== to.pathname ||
    from.searchParams.get("server") !== to.searchParams.get("server")
  );
}

function stop(host: HTMLElement) {
  const animations = active.get(host);
  if (!animations) return;
  if (animations[0]?.id === "page-out") host.inert = false;
  for (const animation of animations) animation.cancel();
  active.delete(host);
}

// Opacity on a parent limits what every glass panel inside it can sample for the blur.
function fade(element: Element, options: KeyframeAnimationOptions, animations: Animation[]) {
  const panel = element.matches(".panel, .stage, .segmented, .round");
  if (panel) {
    animations.push(
      element.animate(
        [{ opacity: 0 }, { opacity: 1, offset: panelReady }, { opacity: 1 }],
        options,
      ),
    );
    for (const child of element.children) {
      animations.push(
        child.animate(
          [
            { opacity: 0, offset: 0 },
            { opacity: 0, offset: contentStart },
          ],
          options,
        ),
      );
    }
  } else if (
    element.matches(".page, .layout, .content, .server-content, header, .heading, .actions") &&
    element.querySelector(".panel, .stage, .segmented, .round")
  ) {
    for (const child of element.children) fade(child, options, animations);
  } else {
    animations.push(element.animate({ opacity: 0, offset: 0 }, options));
  }
}

function move(host: HTMLElement, entering: boolean, distance: number, duration: number) {
  stop(host);
  const options: KeyframeAnimationOptions = {
    duration,
    easing: entering ? "cubic-bezier(0.26, 0.52, 0.28, 1)" : "cubic-bezier(0.3, 0.1, 0.48, 1)",
    direction: entering ? "normal" : "reverse",
    fill: entering ? "none" : "forwards",
  };
  const page =
    document.documentElement.dataset.style !== "solid" && host.querySelector(":scope > .page");
  const motion = host.animate(
    { translate: [`0 ${distance}px`, "0 0"], ...(!page && { opacity: [0, 1] }) },
    { ...options, id: entering ? "page-in" : "page-out" },
  );
  const animations = [motion];
  if (page) fade(page, options, animations);
  active.set(host, animations);
  if (entering) {
    const release = () => {
      if (active.get(host) === animations) active.delete(host);
    };
    void motion.finished.then(release, release);
  }
  return motion;
}

export function revealView(host: HTMLElement, { distance = 10, duration = 320 } = {}) {
  if (!motionEnabled() || document.hidden) return stop(host);
  move(host, true, -distance, duration);
}

export function changePage(host: HTMLElement | undefined, { from, to, complete }: OnNavigate) {
  if (!host || !from || !to) return;
  // SvelteKit commits each navigation when its callback resolves. Share one exit transition so a
  // slower canceled navigation can't put the old page back.
  const pending = exits.get(host);
  if (pending) {
    pending.latest = complete;
    void complete.catch(() => {
      if (pending.latest === complete) pending.skip();
    });
    if (!motionEnabled() || document.hidden) pending.skip();
    return pending.ready;
  }
  if (!changesPage(from.url, to.url)) return;
  if (!motionEnabled() || document.hidden) return stop(host);

  const reveal = () => revealView(host);
  if (active.get(host)?.[0]?.playState === "running") {
    stop(host);
    return reveal;
  }

  const exit = move(host, false, 5, 120);
  host.inert = true;
  const skip = () => {
    if (active.get(host)?.[0] === exit) stop(host);
  };
  document.addEventListener("visibilitychange", skip, { once: true });
  const ready = exit.finished
    .then(
      () => reveal,
      () => undefined,
    )
    .finally(() => {
      document.removeEventListener("visibilitychange", skip);
      exits.delete(host);
    });
  const state = { ready, latest: complete, skip };
  exits.set(host, state);
  void complete.catch(() => {
    if (state.latest === complete) skip();
  });
  return ready;
}
