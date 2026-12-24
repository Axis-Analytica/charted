// About charted: the version, and what charted is to Power BI. The README and the website
// carry the same notice (site/build.mjs checks that the three agree).
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";

export function AboutDialog({ open, onClose, version }: { open: boolean; onClose(): void; version: string }) {
  const { t } = useT();
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={t("About %1", "charted")}
      footer={
        <Button variant="primary" onPress={onClose} autoFocus>
          {t("Close")}
        </Button>
      }
    >
      <p>{t("Version %1", version)}</p>
      <p className="dialog-message">{t("charted works with Power BI project files. It is not affiliated with or endorsed by Microsoft. Power BI is a trademark of Microsoft.")}</p>
    </Dialog>
  );
}
