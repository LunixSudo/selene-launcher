export class DeferredRows {
  private readonly pending = new WeakMap<Element, () => void>();
  private observer?: IntersectionObserver;

  constructor(
    private readonly viewport: string,
    private readonly item: string,
    private readonly margin: number,
  ) {}

  defer() {
    let ready = $state(false);
    return {
      get ready() {
        return ready;
      },
      observe: (node: HTMLElement) => {
        const root = node.closest(this.viewport);
        if (!this.observer || this.observer.root !== root) {
          this.observer = new IntersectionObserver(
            (entries) => {
              for (const entry of entries) {
                if (entry.isIntersecting) this.pending.get(entry.target)?.();
              }
            },
            { root, rootMargin: `${this.margin}px 0px` },
          );
        }
        const observer = this.observer;
        this.pending.set(node, () => {
          ready = true;
        });
        observer.observe(node);
        return () => {
          observer.unobserve(node);
          this.pending.delete(node);
        };
      },
    };
  }

  // Tab can focus an adjacent row before the next intersection callback.
  prepareNeighbours = (event: FocusEvent) => {
    const row = event.target instanceof Element && event.target.closest(this.item);
    if (!row) return;
    if (row.previousElementSibling) this.pending.get(row.previousElementSibling)?.();
    if (row.nextElementSibling) this.pending.get(row.nextElementSibling)?.();
  };
}
