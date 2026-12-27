// A PostgreSQL source that couldn't be read: what happened and what to do, in the user's
// language. The core works out which trouble it is (crates/core/src/postgres.rs), and
// sends the server, database and table it is about as the error's detail.
import { errorMessage, isApiError } from "../bridge/transport";
import type { PostgresProblem } from "../bridge/generated/PostgresProblem";
import { t } from "../i18n";

/** The message for a PostgreSQL error, or null for any other. */
export function postgresGuide(e: unknown): { title: string; detail: string } | null {
  if (!isApiError(e)) return null;
  if (e.code === "passwordRefused") return { title: t("The server didn't accept the password for %1", e.detail ?? ""), detail: t("Enter it again, and check the user name.") };
  if (e.code === "password") return { title: t("%1 needs a password", e.detail ?? ""), detail: t("Enter it once, and it is kept in your system's keyring.") };
  if (e.code !== "postgres" || !e.detail) return null;
  const p = JSON.parse(e.detail) as PostgresProblem;
  const table = p.table ?? "";
  const said = t("The server said: %1", p.said);
  switch (p.trouble) {
    case "password":
      return { title: t("The server didn't accept the password for %1", p.user), detail: t("Enter it again, and check the user name.") };
    case "host":
      return { title: t("There's no server called %1", p.host), detail: t("Check the name, and that you're on the right network or VPN.") };
    case "refused":
      return { title: t("Nothing answers at %1, port %2", p.host, String(p.port)), detail: t("Check the port, and that PostgreSQL is running there and accepts connections from other computers.") };
    case "timeout":
      return { title: t("%1 didn't answer", p.host), detail: t("Check the server name and port, and that you're on the right network or VPN.") };
    case "database":
      return { title: t("The server has no database called %1", p.database), detail: t("Check the name, capital letters included.") };
    case "notAllowed":
      return { title: t("The server doesn't let %1 connect from this computer", p.user), detail: `${t("Ask whoever runs the server to allow it (in pg_hba.conf).")} ${said}` };
    case "encryption":
      return { title: t("charted couldn't make an encrypted connection to %1", p.host), detail: said };
    case "busy":
      return { title: t("%1 isn't taking connections right now", p.host), detail: `${t("Try again in a moment.")} ${said}` };
    case "lost":
      return { title: t("The connection to %1 broke off", p.host), detail: t("The data already loaded is as it was. Try again.") };
    case "table":
      return { title: t("%1 has no table or view called %2", p.database, table), detail: t("It may have been renamed or removed, or %1 can't see it. Choose it again with Get data.", p.user) };
    case "permission":
      return { title: t("%1 may not read %2", p.user, table), detail: t("Ask whoever runs the server for the right to read it (GRANT SELECT).") };
    default:
      return { title: t("charted couldn't read from %1", p.host), detail: said };
  }
}

/** An error's message, a PostgreSQL one with what to do about it. */
export function sourceMessage(e: unknown): string {
  const g = postgresGuide(e);
  return g ? `${g.title}. ${g.detail}` : errorMessage(e);
}

/** Whether a password is what's missing: none kept yet, or the server refused it. */
export const needsPassword = (e: { code: string; detail?: string | null } | null | undefined) => (e?.code === "password" || e?.code === "passwordRefused" ? (e.detail ?? null) : null);
