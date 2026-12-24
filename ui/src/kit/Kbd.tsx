const MAC = typeof navigator !== "undefined" && /Mac/.test(navigator.platform || navigator.userAgent);
const MAC_KEYS: Record<string, string> = { Ctrl: "⌘", Alt: "⌥", Shift: "⇧", Backspace: "⌫" };

/** Zooming in is bound to the key "+" is on, and said as "+". */
const SHOWN: Record<string, string> = { "=": "+", "-": "\u2212" };

/** A shortcut as the keyboard shows it: on macOS "Ctrl+Shift+Z" is "⌘⇧Z". */
export function keyLabel(keys: string): string {
  if (keys === "+") return keys;
  if (!MAC) return keys.split("+").map((k) => SHOWN[k] ?? k).join("+");
  return keys
    .split("+")
    .map((k) => MAC_KEYS[k] ?? SHOWN[k] ?? k)
    .join("");
}

/** Renders a shortcut such as "Ctrl+Shift+Z" as key caps (⌘ ⇧ Z on macOS). */
export function Kbd({ keys }: { keys: string }) {
  const parts = keys === "+" ? ["+"] : keys.split("+").map((k) => (MAC ? MAC_KEYS[k] : undefined) ?? SHOWN[k] ?? k);
  return (
    <span className="kbd" aria-label={keyLabel(keys)}>
      {parts.map((k, i) => (
        <kbd key={`${k}${i}`}>{k}</kbd>
      ))}
    </span>
  );
}
