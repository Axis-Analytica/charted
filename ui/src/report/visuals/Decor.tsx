// Visuals without data: a text box (markdown; double-click to edit), an image (stored
// in the report, or the picture a measure writes) and a shape.
import { textFont } from "../../design/fontNames";
import { ImagePlus } from "lucide-react";
import { useContext, useEffect, useRef, useState } from "react";
import type { Model } from "../../bridge/generated/Model";
import type { Page } from "../../bridge/generated/Page";
import type { Visual } from "../../bridge/generated/Visual";
import { errorMessage, transport } from "../../bridge";
import { useT } from "../../i18n";
import { Markdown } from "../../kit/Markdown";
import { useApp } from "../../state/app";
import { toast } from "../../state/toasts";
import { editVisual, projectionName } from "../../state/report";
import { clear } from "../backdrop";
import { isPlain, ShotContext } from "../plainShot";
import { prop, visualDef } from "../registry";
import type { VisualData } from "../data";
import { pictureSource } from "./pictures";
import { useFit } from "./useFit";

const setObject = (page: Page, visual: Visual, object: string, values: Record<string, unknown>, label: string) =>
  useApp.getState().edit(
    label,
    editVisual(page.id, visual.id, (v) => ({ ...v, objects: { ...v.objects, [object]: { ...(v.objects?.[object] ?? {}), ...values } } })),
  );

export function TextBox({ visual, page }: { visual: Visual; page: Page }) {
  const { t } = useT();
  const def = visualDef("textbox");
  const content = prop<string>(visual.objects, def, "text", "content");
  const [editing, setEditing] = useState(false);
  const ref = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    if (editing) ref.current?.focus();
  }, [editing]);
  const style = {
    fontSize: prop<number>(visual.objects, def, "text", "fontSize"),
    fontFamily: textFont(prop<string>(visual.objects, def, "text", "fontFamily")),
    fontWeight: prop<boolean>(visual.objects, def, "text", "bold") ? 700 : 400,
    textAlign: prop<"left" | "center" | "right">(visual.objects, def, "text", "align"),
    color: prop<string>(visual.objects, def, "text", "color") || undefined,
  };
  const box = useFit<HTMLDivElement>({ size: style.fontSize, on: !editing && !!content && prop<boolean>(visual.objects, def, "text", "fit"), floor: 0.6, spare: 8, scroll: true });
  if (editing)
    return (
      <textarea
        ref={ref}
        className="textbox-edit"
        defaultValue={content}
        aria-label={t("Text")}
        style={style}
        onPointerDown={(e) => e.stopPropagation()}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Escape") setEditing(false);
        }}
        onBlur={(e) => {
          setEditing(false);
          if (e.target.value !== content) setObject(page, visual, "text", { content: e.target.value }, "Edit text");
        }}
      />
    );
  return (
    <div ref={box} className={`textbox ${content ? "" : "is-empty"}`} style={style} onDoubleClick={() => setEditing(true)}>
      {content ? <Markdown text={content} size={style.fontSize} /> : t("Double-click to type")}
    </div>
  );
}

const MIME: Record<string, string> = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", svg: "image/svg+xml" };

/** Asks for an image file and returns it as a data URL. */
export async function chooseImage(title: string): Promise<string | null> {
  const path = await transport.pick({ title: title, filters: [{ name: "Images", extensions: Object.keys(MIME) }] });
  if (!path) return null;
  const bytes = await transport.data({ type: "readImage", path });
  const type = MIME[path.split(".").pop()?.toLowerCase() ?? ""] ?? "application/octet-stream";
  return await new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result));
    r.onerror = () => reject(r.error);
    r.readAsDataURL(new Blob([bytes], { type }));
  });
}

export async function placeImage(page: Page, visual: Visual, title: string) {
  try {
    const src = await chooseImage(title);
    if (src) await setObject(page, visual, "image", { src }, "Set image");
  } catch (e) {
    toast({ kind: "error", title: errorMessage(e) });
  }
}

export function ImageVisual({ visual, page }: { visual: Visual; page: Page }) {
  const { t } = useT();
  const def = visualDef("image");
  const src = prop<string>(visual.objects, def, "image", "src");
  const plain = isPlain(useContext(ShotContext));
  const fit = prop<string>(visual.objects, def, "image", "fit");
  if (!src)
    return (
      <button type="button" className="image-empty" onPointerDown={(e) => e.stopPropagation()} onClick={() => placeImage(page, visual, t("Choose an image"))}>
        <ImagePlus size={28} strokeWidth={1.25} />
        <span>{t("Choose an image")}</span>
      </button>
    );
  // Said, so that the agent takes it for a picture and not for an empty space.
  if (plain) return <div className="image-empty">{t("A picture")}</div>;
  return <img className="image-visual" src={src} alt={prop<string>(visual.objects, def, "image", "alt")} style={{ objectFit: fit as "contain" | "cover" | "fill" }} draggable={false} />;
}

/** The picture in a field's value: a custom graphic that a measure writes, at any size. */
export function DataPicture({ visual, model, data }: { visual: Visual; model: Model; data: VisualData }) {
  const { t } = useT();
  const def = visualDef("image");
  const field = visual.roles.picture![0]!;
  const value = data.columns.get("picture:0")?.get(0) as unknown;
  if (value === null || value === undefined || value === "") return <div className="visual-message">{t("No data")}</div>;
  const src = pictureSource(value);
  const name = projectionName(model, field, t);
  if (!src) return <div className="visual-message">{t("\"%1\" doesn't hold a picture. Its value has to start with data:image/.", name)}</div>;
  const fit = prop<"contain" | "cover" | "fill">(visual.objects, def, "image", "fit");
  return <img className="image-visual" src={src} alt={prop<string>(visual.objects, def, "image", "alt") || name} style={{ objectFit: fit }} decoding="async" draggable={false} />;
}

export function Shape({ visual }: { visual: Visual }) {
  const def = visualDef("shape");
  const kind = prop<string>(visual.objects, def, "shape", "kind");
  const p = <T,>(name: string) => prop<T>(visual.objects, def, "shape", name);
  const fill = p<boolean>("fillShow") ? clear(p<string>("fill") || "var(--accent-soft)", p<number>("transparency")) : "none";
  const stroke = clear(p<string>("outline") || "var(--accent)", p<number>("outlineTransparency"));
  const width = p<boolean>("outlineShow") ? p<number>("weight") : 0;
  const radius = p<number>("radius");
  const { width: w, height: h } = visual.position;
  const s = width / 2;
  return (
    <svg className="shape-visual" viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" aria-hidden>
      {kind === "ellipse" && <ellipse cx={w / 2} cy={h / 2} rx={Math.max(0, w / 2 - s)} ry={Math.max(0, h / 2 - s)} fill={fill} stroke={stroke} strokeWidth={width} />}
      {(kind === "rectangle" || kind === "roundedRectangle") && (
        <rect x={s} y={s} width={Math.max(0, w - width)} height={Math.max(0, h - width)} rx={radius || (kind === "roundedRectangle" ? Math.min(w, h) * 0.15 : 0)} fill={fill} stroke={stroke} strokeWidth={width} />
      )}
      {kind === "line" && <line x1={0} y1={h / 2} x2={w} y2={h / 2} stroke={stroke} strokeWidth={width} />}
      {kind === "arrow" && <polygon points={`0,${h * 0.3} ${w * 0.65},${h * 0.3} ${w * 0.65},0 ${w},${h / 2} ${w * 0.65},${h} ${w * 0.65},${h * 0.7} 0,${h * 0.7}`} fill={fill} stroke={stroke} strokeWidth={width} strokeLinejoin="round" />}
    </svg>
  );
}
