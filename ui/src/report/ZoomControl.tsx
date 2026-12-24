// The zoom at the end of the page tabs' row: out, the size now (with a menu of sizes), in.
import { ChevronDown, Minus, Plus } from "lucide-react";
import { ToolButton } from "../app/commandViews";
import { COMMANDS } from "../app/catalog";
import { useLanguage, useT } from "../i18n";
import { Menu } from "../kit/Menu";
import { MAX_ZOOM, MIN_ZOOM, type Slot, useZoom, ZOOM_MENU, zoomStep, zoomTo } from "../state/zoom";

export function ZoomControl({ slot }: { slot: Slot }) {
  const { t } = useT();
  const locale = useLanguage((s) => s.locale);
  const scale = useZoom((s) => s.scale[slot]);
  const zoom = useZoom((s) => s.zoom[slot]);
  const percent = (z: number) => new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 0 }).format(z);
  const fit = COMMANDS["zoom-fit"];
  return (
    <div className="zoom-control" role="group" aria-label={t("Zoom")}>
      <ToolButton name={t("Zoom out")} icon={<Minus size={14} />} keys={COMMANDS["zoom-out"].keys} disabled={scale <= MIN_ZOOM} onPress={() => zoomStep(slot, -1)} />
      <Menu
        label={t("Zoom: %1", percent(scale))}
        className="tool zoom-percent"
        end
        groups={[
          { items: [{ id: "fit", label: t(fit.label), shortcut: fit.keys, checked: zoom === "fit", run: () => zoomTo(slot, "fit") }] },
          { items: ZOOM_MENU.map((z) => ({ id: String(z), label: percent(z), shortcut: z === 1 ? COMMANDS["zoom-actual"].keys : undefined, checked: zoom !== "fit" && Math.abs(zoom - z) < 0.005, run: () => zoomTo(slot, z) })) },
        ]}
        trigger={
          <>
            {percent(scale)}
            <ChevronDown size={12} className="tool-chevron" />
          </>
        }
      />
      <ToolButton name={t("Zoom in")} icon={<Plus size={14} />} keys={COMMANDS["zoom-in"].keys} disabled={scale >= MAX_ZOOM} onPress={() => zoomStep(slot, 1)} />
    </div>
  );
}
