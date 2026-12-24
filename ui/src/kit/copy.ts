/** Puts text on the clipboard. The text may still be loading: a ClipboardItem holding a
 * promise keeps the keypress's permission to write while the rows arrive. */
export async function copyToClipboard(text: Promise<string>): Promise<void> {
  if (typeof ClipboardItem !== "undefined" && navigator.clipboard?.write) {
    try {
      await navigator.clipboard.write([new ClipboardItem({ "text/plain": text.then((s) => new Blob([s], { type: "text/plain" })) })]);
      return;
    } catch {
      // Fall through to the plain API (older engines reject promised items).
    }
  }
  const s = await text;
  if (navigator.clipboard?.writeText) return navigator.clipboard.writeText(s);
  const area = document.createElement("textarea");
  area.value = s;
  document.body.append(area);
  area.select();
  document.execCommand("copy");
  area.remove();
}
