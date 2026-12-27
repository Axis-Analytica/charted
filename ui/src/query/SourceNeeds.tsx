// The dialogs for what a source needs before a request can go on (state/sourceNeeds.ts).
import { useSourceNeeds } from "../state/sourceNeeds";
import { ConsentDialog, PasswordDialog } from "./NewSource";
import "./query.css";

export function SourceNeedsDialog() {
  const need = useSourceNeeds((s) => s.need);
  if (!need) return null;
  return need.kind === "consent" ? <ConsentDialog name={need.about} onDone={need.answer} /> : <PasswordDialog connection={need.about} refused={need.refused} onDone={need.answer} />;
}
