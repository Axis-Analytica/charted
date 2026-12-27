// Buttons and page navigators. In reading view a click acts; while editing a click
// selects the visual and Ctrl+click acts (the canvas leaves Ctrl+click on these to them).
import { ArrowLeft, ArrowRight, Bookmark, ChevronsRight, CircleHelp, CornerDownRight, Info, MessageCircleQuestion, RotateCcw } from "lucide-react";
import { type CSSProperties, type MouseEvent, useContext } from "react";
import type { Model } from "../../bridge/generated/Model";
import type { Page } from "../../bridge/generated/Page";
import type { Visual } from "../../bridge/generated/Visual";
import { useT } from "../../i18n";
import { keyLabel } from "../../kit/Kbd";
import { useReport } from "../../state/report";
import { buttonAction, goToPage, navigatorPages, runAction } from "../actions";
import { clear, cssFit, cssImage } from "../backdrop";
import { isPlain, ShotContext } from "../plainShot";
import { prop, visualDef } from "../registry";
import { fontStack } from "../../design/fontNames";
import { useFit } from "./useFit";
import "../building.css";

const ICONS = { back: ArrowLeft, bookmark: Bookmark, pageNavigation: ChevronsRight, drillthrough: CornerDownRight, information: Info, leftArrow: ArrowLeft, rightArrow: ArrowRight, help: CircleHelp, reset: RotateCcw, qna: MessageCircleQuestion } as const;

/** Whether a click on a button acts now: always in reading view, with Ctrl while editing. */
const acts = (e: MouseEvent, reading: boolean) => reading || e.ctrlKey || e.metaKey;

export function ActionButton({ visual, page, model }: { visual: Visual; page: Page; model: Model }) {
  const { t } = useT();
  const reading = useReport((s) => s.reading);
  const def = visualDef("actionButton");
  const p = (object: string, name: string) => prop<unknown>(visual.objects, def, object, name);
  const kind = String(p("button", "kind"));
  const Icon = ICONS[kind as keyof typeof ICONS];
  const text = String(p("button", "text") ?? "");
  const action = buttonAction(visual);
  const label = useFit<HTMLSpanElement>({ size: Number(p("button", "fontSize")), on: !!text, floor: 0.6 });
  const tip = action.tooltip || (reading ? "" : t("%1+click to use the button", keyLabel("Ctrl")));
  const color = (object: string, name: string) => (p(object, name) as string) || "";
  const num = (object: string, name: string) => Number(p(object, name));
  const filled = !!p("button", "fillShow");
  // A state that says nothing keeps the button's own fill, so its text stays readable.
  const fill = (state: string, base: string) => (color(state, "fill") || num(state, "transparency") ? clear(color(state, "fill") || base, num(state, "transparency")) : undefined);
  const own = color("button", "fill") || "var(--bg-raised)";
  const withoutPicture = isPlain(useContext(ShotContext));
  const image = filled && !withoutPicture ? cssImage(color("button", "image")) : undefined;
  const plain = filled && !image && !color("button", "fill") && !num("button", "transparency");
  const border = !!p("button", "border");
  const family = color("button", "fontFamily");
  const style = {
    "--btn-fill": filled ? (plain ? undefined : clear(own, num("button", "transparency"))) : "transparent",
    "--btn-color": color("button", "color") || undefined,
    "--btn-hover-fill": filled ? fill("hover", own) : undefined,
    "--btn-hover-color": color("hover", "color") || undefined,
    "--btn-pressed-fill": filled ? fill("pressed", own) : undefined,
    "--btn-pressed-color": color("pressed", "color") || undefined,
    fontSize: num("button", "fontSize"),
    fontFamily: family ? fontStack(family) : undefined,
    fontWeight: p("button", "bold") ? undefined : 400,
    justifyContent: { left: "flex-start", right: "flex-end" }[color("button", "align")],
    alignItems: { top: "flex-start", bottom: "flex-end" }[color("button", "valign")],
    paddingBlock: p("button", "valign") === "middle" ? undefined : 4,
    borderColor: border && (color("button", "borderColor") || num("button", "borderTransparency")) ? clear(color("button", "borderColor") || "var(--border-strong, var(--border))", num("button", "borderTransparency")) : undefined,
    borderWidth: border ? num("button", "borderWidth") : undefined,
    borderRadius: p("button", "rounded") && visual.objects?.button?.radius !== undefined ? num("button", "radius") : undefined,
  } as CSSProperties;
  return (
    <button
      type="button"
      className={`action-button ${p("button", "border") ? "has-border" : ""} ${p("button", "rounded") ? "is-rounded" : ""} ${reading ? "is-live" : ""}`}
      data-action={action.type}
      style={style}
      title={tip || undefined}
      aria-label={text || tip || t("Button")}
      onClick={(e) => {
        if (!acts(e, reading)) return;
        e.stopPropagation();
        runAction(model, page, action, t);
      }}
    >
      {image && <i className="action-button-image" aria-hidden style={{ backgroundImage: image, backgroundSize: cssFit(color("button", "fit")), opacity: 1 - num("button", "transparency") / 100 }} />}
      {Icon && <Icon color={color("button", "iconColor") || undefined} size={Math.round(Number(p("button", "fontSize")) * 1.2)} aria-hidden />}
      {text && <span ref={label}>{text}</span>}
    </button>
  );
}

export function PageNavigator({ visual, page, model }: { visual: Visual; page: Page; model: Model }) {
  const { t } = useT();
  const reading = useReport((s) => s.reading);
  const def = visualDef("pageNavigator");
  const p = (name: string) => prop<unknown>(visual.objects, def, "navigator", name);
  const pages = navigatorPages(model, !!p("showHidden"));
  const style = {
    "--nav-fill": (p("fill") as string) || undefined,
    "--nav-selected": (p("selectedFill") as string) || undefined,
    "--nav-color": (p("color") as string) || undefined,
    fontSize: Number(p("fontSize")),
  } as CSSProperties;
  return (
    <nav className={`page-navigator is-${String(p("orientation"))} ${reading ? "is-live" : ""}`} style={style} aria-label={t("Page navigator")}>
      {pages.map((x) => (
        <button
          key={x.id}
          type="button"
          className={`page-nav-button ${x.id === page.id ? "is-current" : ""}`}
          aria-current={x.id === page.id ? "page" : undefined}
          title={reading ? undefined : t("%1+click to go to %2", keyLabel("Ctrl"), x.name)}
          onClick={(e) => {
            if (!acts(e, reading)) return;
            e.stopPropagation();
            goToPage(x.id);
          }}
        >
          {x.name}
        </button>
      ))}
    </nav>
  );
}
