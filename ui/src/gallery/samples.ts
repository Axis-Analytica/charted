// What the sample gallery says of each report: the question it answers, the idea its
// design follows and where that idea is from. The reports themselves are the core's
// (crates/core/src/gallery); the ids are the same there, and so are the source pages, as
// the shell opens no others (gallery::SOURCES; crates/core/tests/gallery.rs compares).
import { msg } from "../i18n";

export interface GallerySample {
  id: string;
  title: string;
  /** The made-up company; its project is called that. Not translated. */
  company: string;
  question: string;
  idea: string;
  source: { by: string; page: string; url: string };
}

export const SAMPLES: GallerySample[] = [
  {
    id: "executive-summary",
    title: msg("Executive summary"),
    company: "Alder Lane Cycles",
    question: msg("How did the year go, and what needs attention?"),
    idea: msg("Each title says what its chart shows, so nobody has to find the conclusion alone. What was measured is in smaller type under it."),
    source: { by: "Storytelling with Data", page: "Declutter! (and question default settings)", url: "https://www.storytellingwithdata.com/blog/2019/5/13/declutter-and-question-defaults" },
  },
  {
    id: "sales-target",
    title: msg("Sales against target"),
    company: "Kestrel Row Supplies",
    question: msg("Are we on track for the year, and who is behind?"),
    idea: msg("A number says little without something to compare it with. The charts show the distance to the target itself, so nobody has to work it out."),
    source: { by: "Stephen Few, Perceptual Edge", page: "Common Pitfalls in Dashboard Design", url: "http://www.perceptualedge.com/articles/Whitepapers/Common_Pitfalls.pdf" },
  },
  {
    id: "budget-variance",
    title: msg("Budget variance"),
    company: "Quillmere Foods",
    question: msg("Where are we over budget, and what makes it so?"),
    idea: msg("Every variance is worked out, drawn and given its sign. Red and green mean bad and good, and nothing else on the page has a color."),
    source: { by: "IBCS Association", page: "Application of semantic notation: which rules are mandatory, which optional?", url: "https://www.ibcs.com/wp-content/uploads/2018/12/IBCSWorkingGroup-Mandatory-vs-optional_2018-12-13_jf.pdf" },
  },
  {
    id: "support-desk",
    title: msg("Support desk"),
    company: "Wrenfield Software",
    question: msg("Are customers answered in time, and where does the queue grow?"),
    idea: msg("Color is used only where it means something. One team stands out in red because the others are gray, and all are drawn to the same scale."),
    source: { by: "Stephen Few, Perceptual Edge", page: "Practical Rules for Using Color in Charts", url: "http://www.perceptualedge.com/articles/visual_business_intelligence/rules_for_using_color.pdf" },
  },
  {
    id: "retail-sales",
    title: msg("Sales overview"),
    company: "Harbor & Pine",
    question: msg("What sells, where, and is it more than last year?"),
    idea: msg("One screen that starts with the totals at the top left and gets more detailed on the way down. The slicers let the reader ask further."),
    source: { by: "Microsoft Learn", page: "Tips for designing a great Power BI dashboard", url: "https://learn.microsoft.com/en-us/power-bi/create-reports/service-dashboards-design-tips" },
  },
];

export const sampleOf = (id: string) => SAMPLES.find((s) => s.id === id);

/** The pictures of their pages (tools/gallery-pictures.mjs takes them), by id and mode. */
const PICTURES = import.meta.glob<string>("./pictures/*.webp", { eager: true, query: "?url", import: "default" });
export const picture = (id: string, mode: "light" | "dark") => PICTURES[`./pictures/${id}-${mode}.webp`];
