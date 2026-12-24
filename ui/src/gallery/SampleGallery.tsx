// The sample gallery: designed reports, each with a picture of its page, the question it
// answers and the idea behind its design with its source. Each can be opened, or be the
// start of a report on other tables (Start from a schema, with the sample's tables).
import { ArrowUpRight, Lightbulb } from "lucide-react";
import { openFromGallery, startFromTemplate } from "../app/projects";
import { transport } from "../bridge";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { type GallerySample, picture, SAMPLES } from "./samples";
import { useGallery } from "./state";
import "../query/query.css";
import "./gallery.css";

export function SampleGalleryDialog() {
  const { t } = useT();
  const open = useGallery((s) => s.open);
  const close = useGallery((s) => s.close);
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && close()}
      title={t("Sample reports")}
      width={980}
      footer={
        <>
          <span className="sg-note">{t("The companies and their numbers are made up. charted's export check finds nothing on these pages that Power BI would show differently.")}</span>
          <Button variant="ghost" onPress={close}>
            {t("Close")}
          </Button>
        </>
      }
    >
      <p className="sg-lead">{t("Each report answers one question. Open one to take it apart, or put its design on your own tables.")}</p>
      <ul className="sg-list">
        {SAMPLES.map((s) => (
          <Sample key={s.id} sample={s} />
        ))}
      </ul>
    </Dialog>
  );
}

function Sample({ sample: s }: { sample: GallerySample }) {
  const { t } = useT();
  const title = t(s.title);
  return (
    <li className="sg-item" aria-labelledby={`sg-${s.id}`} data-sample={s.id}>
      <span className="sg-shot">
        {(["light", "dark"] as const).map((mode) => (
          // What it shows is said in words beside it.
          <img key={mode} className={`is-${mode}`} src={picture(s.id, mode)} alt="" loading="lazy" width={320} height={180} />
        ))}
      </span>
      <div className="sg-text">
        <h3 id={`sg-${s.id}`}>
          {title}
          <span dir="auto">{s.company}</span>
        </h3>
        <p className="sg-question">{t(s.question)}</p>
        <p className="sg-idea">
          <Lightbulb size={14} aria-hidden />
          <span>
            {t(s.idea)}{" "}
            <button type="button" className="link-btn sg-source" title={s.source.url} onClick={() => void transport.openIssue(s.source.url)}>
              <bdi>
                {s.source.by}: {s.source.page}
              </bdi>
              <ArrowUpRight size={12} aria-hidden />
            </button>
          </span>
        </p>
        <div className="sg-actions">
          <Button variant="primary" aria-label={t("Open %1", title)} onPress={() => openFromGallery(s.id)}>
            {t("Open")}
          </Button>
          <Button aria-label={t("Use %1 as a template", title)} onPress={() => startFromTemplate(s.id)}>
            {t("Use as a template…")}
          </Button>
        </div>
      </div>
    </li>
  );
}
