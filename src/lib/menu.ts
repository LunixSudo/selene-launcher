/** Handle keyboard focus in action menus, including disabled entries and links. */
export function focusMenuItem(menu: HTMLElement, key: string) {
  const items = [...menu.querySelectorAll<HTMLElement>("button:enabled, a[href]")];
  if (!items.length) return;
  const active = document.activeElement;
  const index = active instanceof HTMLElement ? items.indexOf(active) : -1;
  if (key === "Home" || (key === "ArrowDown" && index < 0)) items[0]?.focus();
  else if (key === "End" || (key === "ArrowUp" && index < 0)) items.at(-1)?.focus();
  else {
    const step = key === "ArrowDown" ? 1 : -1;
    items[(index + step + items.length) % items.length]?.focus();
  }
}

export function navigateMenu(event: KeyboardEvent, dismiss: () => void) {
  if (event.defaultPrevented || event.isComposing) return;
  if (event.key === "Escape" || event.key === "Tab") {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
    }
    dismiss();
    return;
  }
  if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) return;
  if (event.currentTarget instanceof HTMLElement) {
    event.preventDefault();
    focusMenuItem(event.currentTarget, event.key);
  }
}
