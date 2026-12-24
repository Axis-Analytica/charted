// The text settings an object of a visual has, as CSS.
import type { CSSProperties } from "react";
import type { Visual } from "../../bridge/generated/Visual";
import { fontStack } from "../../design/fontNames";
import { prop, type VisualDef } from "../registry";

export function textStyle(objects: Visual["objects"], def: VisualDef | undefined, object: string): CSSProperties {
  const p = (name: string) => prop<unknown>(objects, def, object, name);
  const family = p("fontFamily");
  return { fontSize: Number(p("fontSize")) || undefined, color: (p("color") as string) || undefined, fontFamily: typeof family === "string" && family ? fontStack(family) : undefined };
}
