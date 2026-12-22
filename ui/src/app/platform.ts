// What frames the app's window, which decides where the menus and the title go.
//   "mac":     the desktop app on macOS: a native title bar and the menu bar at the top
//              of the screen. The window's own top bar then leaves out what those
//              already show (the project's name, the File menu).
//   "windows": the desktop app on Windows: a native title bar with its own close
//              button, and menus in the window.
//   "plain":   everything else: Linux (under Omarchy the window has no decorations)
//              and a browser tab. The window's top bar carries it all.
// A browser on a Mac is "plain" too: there is no native menu there. `?chrome=mac` or
// `?chrome=windows` in the address overrides it, for development and the tests.
import { isTauri } from "@tauri-apps/api/core";

export type Chrome = "mac" | "windows" | "plain";

export function detectChrome(tauri: boolean, platform: string, override: string | null): Chrome {
  if (override === "mac" || override === "windows" || override === "plain") return override;
  if (!tauri) return "plain";
  if (/Mac/i.test(platform)) return "mac";
  if (/Win/i.test(platform)) return "windows";
  return "plain";
}

export const chrome: Chrome =
  typeof navigator === "undefined" || typeof location === "undefined" ? "plain" : detectChrome(isTauri(), navigator.platform || navigator.userAgent, new URLSearchParams(location.search).get("chrome"));

/** The menus are in the system's menu bar, not in the window. */
export const nativeMenu = chrome === "mac";
/** The window has a native title bar with its own close button and title. */
export const nativeFrame = chrome !== "plain";
