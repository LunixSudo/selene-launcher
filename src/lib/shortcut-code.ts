export function shortcutCode(event: Pick<KeyboardEvent, "code" | "key" | "keyCode">) {
  if (event.code && event.code !== "Unidentified") return event.code;

  // WebView2 can omit the scan code for virtual keystrokes. The virtual key
  // still identifies Ctrl+P when the active layout reports «з».
  const vk = event.keyCode;
  if (vk >= 65 && vk <= 90) return `Key${String.fromCharCode(vk)}`;
  if (/^[a-z]$/i.test(event.key)) return `Key${event.key.toUpperCase()}`;
  if (event.key === "+" || event.key === "=") return "Equal";
  if (event.key === "-") return "Minus";
  if (event.key === "0") return "Digit0";
  return event.key;
}
