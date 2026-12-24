import { type ComponentPropsWithoutRef, forwardRef, type ReactNode } from "react";

export function EmptyState({ icon, title, children, actions }: { icon?: ReactNode; title: string; children?: ReactNode; actions?: ReactNode }) {
  return (
    <div className="empty">
      {icon && <div className="empty-icon">{icon}</div>}
      <div className="empty-title">{title}</div>
      {children && <div className="empty-text">{children}</div>}
      {actions && <div className="empty-actions">{actions}</div>}
    </div>
  );
}

export function Spinner({ size = 16, label }: { size?: number; label?: string }) {
  return <span className="spinner" style={{ width: size, height: size }} role="progressbar" aria-label={label} />;
}

export function Badge({ children, tone = "neutral" }: { children: ReactNode; tone?: "neutral" | "accent" | "danger" | "warning" }) {
  return <span className={`badge badge-${tone}`}>{children}</span>;
}

export function Banner({ tone, children, actions }: { tone: "info" | "warning" | "danger"; children: ReactNode; actions?: ReactNode }) {
  return (
    <div className={`banner banner-${tone}`} role={tone === "danger" ? "alert" : "status"}>
      <div className="banner-text">{children}</div>
      {actions && <div className="banner-actions">{actions}</div>}
    </div>
  );
}

/** The text box of a search: a plain input that asks the system to keep its typing help
 * out (completion, correction, capitals, spelling). What is typed is matched against
 * names, and on macOS the inline suggestion bubble otherwise sits under the box, over
 * the list being searched. Every search box uses this, so they all behave alike. */
export const SearchInput = forwardRef<HTMLInputElement, ComponentPropsWithoutRef<"input">>(function SearchInput(props, ref) {
  return <input ref={ref} autoComplete="off" autoCorrect="off" autoCapitalize="off" spellCheck={false} {...props} />;
});
