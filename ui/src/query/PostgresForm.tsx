// Getting data from PostgreSQL: where the server is and who signs in, then the tables and
// views that user can read, to choose from. Connecting comes first, so a wrong name or
// password is put right here, beside the fields it is about.
import { useMemo, useState } from "react";
import { type ApiError, isApiError, transport } from "../bridge";
import type { PostgresTable } from "../bridge/generated/PostgresTable";
import type { Query } from "../bridge/generated/Query";
import { followsSystem } from "../design/theme";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { SearchInput, Spinner } from "../kit/misc";
import { ConsentDialog, newQuery } from "./NewSource";
import { sourceMessage } from "./postgresGuide";

const keyOf = (x: PostgresTable) => JSON.stringify([x.schema, x.name]);

export function PostgresForm({ queries, onDone }: { queries: Query[]; onDone(qs: Query[] | null): void }) {
  const { t } = useT();
  // Another table of a database the project already reads: only the choosing is left.
  const last = useMemo(() => queries.map((q) => q.source).findLast((s) => s.kind === "postgres"), [queries]);
  const [v, setV] = useState({ host: last?.host ?? "localhost", port: String(last?.port ?? 5432), database: last?.database ?? "", user: last?.user ?? "", password: "" });
  const [tables, setTables] = useState<PostgresTable[] | null>(null);
  const [chosen, setChosen] = useState<string[]>([]);
  const [search, setSearch] = useState("");
  const [error, setError] = useState<ApiError | string | null>(null);
  const [consent, setConsent] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const at = { host: v.host.trim(), port: Number(v.port) || 5432, database: v.database.trim(), user: v.user.trim() };

  const connect = async () => {
    setError(null);
    if (!at.host || !at.database || !at.user) return setError(t("Fill in the server, the database and the user name."));
    if (!(at.port >= 1 && at.port <= 65535)) return setError(t("A port is a number from 1 to 65535."));
    setBusy(true);
    try {
      if (v.password) await transport.rpc({ type: "setPassword", ...at, password: v.password });
      const list = JSON.parse(new TextDecoder().decode(await transport.data({ type: "postgresTables", ...at }))) as PostgresTable[];
      setTables(list);
      setChosen([]);
    } catch (e) {
      if (isApiError(e) && e.code === "consent" && e.detail) setConsent(e.detail);
      else setError(isApiError(e) ? e : String(e));
    } finally {
      setBusy(false);
    }
  };

  const add = () => {
    const made: Query[] = [];
    for (const x of tables ?? []) if (chosen.includes(keyOf(x))) made.push(newQuery(x.name, { kind: "postgres", ...at, schema: x.schema, table: x.name }, [...queries, ...made]));
    onDone(made);
  };

  const input = (k: keyof typeof v, label: string, type = "text", hint?: string) => (
    <label className="field">
      <span className="field-label">{label}</span>
      <input
        className="input"
        type={type}
        aria-label={label}
        value={v[k]}
        placeholder={hint}
        autoComplete="off"
        spellCheck={false}
        disabled={busy}
        onChange={(e) => {
          setV((o) => ({ ...o, [k]: e.target.value }));
          // The list is another connection's.
          setTables(null);
        }}
        onKeyDown={(e) => e.stopPropagation()}
      />
    </label>
  );

  const words = search.trim().toLowerCase();
  const shown = tables?.filter((x) => `${x.schema}.${x.name}`.toLowerCase().includes(words)) ?? [];
  const schemas = [...new Set(shown.map((x) => x.schema))];

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onDone(null)}
      title={t("PostgreSQL database")}
      width={520}
      modal
      footer={
        <>
          <Button variant="ghost" onPress={() => onDone(null)}>
            {t("Cancel")}
          </Button>
          {tables ? (
            <Button variant="primary" isDisabled={!chosen.length} onPress={add}>
              {t("OK")}
            </Button>
          ) : (
            <Button variant="primary" isDisabled={busy} onPress={connect}>
              {t("Connect")}
            </Button>
          )}
        </>
      }
    >
      <form className="qe-form" onSubmit={(e) => (e.preventDefault(), void connect())}>
        <div className="qe-row">
          {input("host", t("Server"))}
          {input("port", t("Port"), "number")}
        </div>
        {input("database", t("Database"))}
        <div className="qe-row">
          {input("user", t("User name"))}
          {input("password", t("Password"), "password", t("Empty: the one kept"))}
        </div>
        <p className="qe-hint">{followsSystem() ? t("The password is kept in your system's keychain, never in the project.") : t("The password is kept in your desktop keyring, never in the project.")}</p>
        {/* Enter connects. */}
        <button type="submit" hidden disabled={busy} />
        {busy && <Spinner />}
        {error && (
          <p className="qe-error" role="alert">
            {typeof error === "string" ? error : sourceMessage(error)}
          </p>
        )}
      </form>
      {tables && !busy && (
        <div className="qe-form qe-tables">
          {tables.length === 0 ? (
            <p className="qe-hint">{t("There are no tables or views here. Check the database name.")}</p>
          ) : (
            <>
              <label className="pane-search">
                <SearchInput value={search} placeholder={t("Search tables")} aria-label={t("Search tables")} onChange={(e) => setSearch(e.target.value)} onKeyDown={(e) => e.stopPropagation()} />
              </label>
              <div className="qe-nav-list" role="group" aria-label={t("Tables")}>
                {schemas.map((s) => (
                  <div key={s} role="group" aria-label={s}>
                    <div className="qe-nav-file">{s}</div>
                    {shown
                      .filter((x) => x.schema === s)
                      .map((x) => (
                        <label key={x.name} className="qe-nav-item" title={x.readable ? undefined : t("%1 may not read this table", at.user)}>
                          <input type="checkbox" disabled={!x.readable} checked={chosen.includes(keyOf(x))} onChange={(e) => setChosen((c) => (e.target.checked ? [...c, keyOf(x)] : c.filter((k) => k !== keyOf(x))))} />
                          <span className="qe-table-name">{x.name}</span>
                          {x.view && <span className="qe-hint">{t("SQL view")}</span>}
                          {!x.readable && <span className="qe-hint">{t("No right to read it")}</span>}
                        </label>
                      ))}
                  </div>
                ))}
                {shown.length === 0 && <p className="qe-hint">{t("No table matches \"%1\".", search.trim())}</p>}
              </div>
            </>
          )}
        </div>
      )}
      {consent && (
        <ConsentDialog
          name={consent}
          onDone={(given) => {
            setConsent(null);
            if (given) void connect();
          }}
        />
      )}
    </Dialog>
  );
}
