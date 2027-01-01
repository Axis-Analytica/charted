// The ready-made models of Start from an idea: what each is called, what its page answers,
// and the words that lead to it. The models are the core's (crates/core/src/gallery/ideas.rs,
// and four of the sample gallery's); the ids are the same there (crates/core/tests/gallery.rs
// compares).
//
// `words` are translated as a list: a catalog gives what people say in its language, not
// these words one by one. English ones count in every language.
import { msg } from "../i18n";

export interface Idea {
  id: string;
  title: string;
  about: string;
  /** Separated by commas. A word also stands for what begins with it: "donat" for donations.
   * After the semicolon: words that many a business says, which count for less. */
  words: string;
}

export const IDEAS: Idea[] = [
  { id: "cafe", title: msg("Café or restaurant"), about: msg("What sells, and when it is busy"), words: msg("café, coffee, restaurant, bakery, bar, pub, food truck, menu, kitchen, lunch, drinks, dishes, meals, takeaway") },
  { id: "retail-sales", title: msg("Shop or web shop"), about: msg("What sells, where, and what is left after costs"), words: msg("retail, web shop, online shop, e-commerce, ecommerce, boutique, merchandise; shop, store, products, sell, orders") },
  { id: "salon", title: msg("Salon or barber"), about: msg("Services, stylists, and who doesn't turn up"), words: msg("salon, hair, barber, beauty, nails, spa, massage, stylist, tattoo") },
  { id: "clinic", title: msg("Clinic or practice"), about: msg("Appointments, waiting time and missed visits"), words: msg("clinic, doctor, dentist, patient, physio, therapist, therapy, vet, medical, health, hospital, appointment") },
  { id: "gym", title: msg("Gym or studio"), about: msg("Visits, classes and members"), words: msg("gym, fitness, yoga, pilates, dance, sports club, trainer, workout; studio, members, membership, classes") },
  { id: "trades", title: msg("Trades and repairs"), about: msg("Which jobs are worth taking"), words: msg("plumb, electrician, carpenter, builder, construction, roof, painter, repair, mechanic, garage, cleaning, garden, landscap, handyman; building, workshop, jobs, van") },
  { id: "subscriptions", title: msg("App or subscriptions"), about: msg("Monthly income, new customers and why they leave"), words: msg("subscription, subscriber, app, software, saas, newsletter, plans, churn, monthly income, recurring, streaming") },
  { id: "stays", title: msg("Hotel or holiday lets"), about: msg("Nights booked, and through whom"), words: msg("hotel, hostel, bed and breakfast, airbnb, holiday let, holiday home, vacation rental, guest house, cabin, campsite, rooms, guests, bookings, nights") },
  { id: "agency", title: msg("Agency or consultancy"), about: msg("Hours, fees and clients"), words: msg("agency, consult, freelanc, designer, design studio, lawyer, law firm, accountant, architect, timesheet, billable; marketing, clients, projects, hours") },
  { id: "courses", title: msg("School or courses"), about: msg("Places taken, and who finishes"), words: msg("course, school, students, teach, teacher, tutor, lessons, training, workshops, university, academy, enrol, education") },
  { id: "charity", title: msg("Charity or club"), about: msg("Who gives, and to what"), words: msg("charity, donat, donor, fundrais, nonprofit, non-profit, church, foundation, volunteer, appeal, association, cause") },
  { id: "deliveries", title: msg("Deliveries"), about: msg("Whether they arrive in time"), words: msg("deliver, courier, logistics, transport, shipping, freight, parcel, truck, driver, fleet, warehouse, depot") },
  { id: "factory", title: msg("Production"), about: msg("What is made, and what goes to waste"), words: msg("factory, manufactur, production, machine, plant, brewery, assembly, scrap, downtime, shift, pieces") },
  { id: "sales-target", title: msg("Sales team"), about: msg("Sales against target, by person"), words: msg("sales team, sales people, salespeople, sales rep, target, quota, commission, pipeline, territory") },
  { id: "budget-variance", title: msg("Budget and spending"), about: msg("Where the money goes, against the plan"), words: msg("budget, spending, expenses, costs, department, finance, forecast, actuals, variance") },
  { id: "support-desk", title: msg("Support desk"), about: msg("Answers in time, and open questions"), words: msg("support, helpdesk, help desk, tickets, customer service, call center, call centre, complaints, service desk") },
];

export const ideaOf = (id: string) => IDEAS.find((i) => i.id === id);

/** Lower case, without accents, each word between single spaces. */
const plain = (s: string) =>
  ` ${s
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim()} `;

/** Shorter words stand only for themselves: "bar" isn't "barber", nor "app" "apples". */
const WHOLE = 4;

const has = (text: string, word: string) => {
  const w = plain(word).trim();
  if (!w) return false;
  if (w.length >= WHOLE) return text.includes(` ${w}`);
  return text.includes(` ${w} `) || text.includes(` ${w}s `);
};

/** The words of a list, those of any business apart. */
function lists(words: string): { own: string[]; common: string[] } {
  const [own = "", common = ""] = words.split(/[;؛]/);
  const list = (s: string) => s.split(/[,،]/).map((w) => w.trim());
  return { own: list(own), common: list(common) };
}

/** The models the text is about, closest first: those with the most of their own words in it.
 * Words of any business only matter where those don't decide: a café with two shops that
 * wants to see what sells is a café. Nor does what is said first count for more than half a
 * word, though people do begin with what they do. */
export function matches(text: string, t: (s: string) => string): Idea[] {
  // Arabic writes "the", "and" and "for" together with the word.
  const said = plain(text).replace(/ (?:و|ل|ب)?(?:ال|لل)(?=\p{L}{3})/gu, " ");
  const at = (words: string[]) => [...new Set(words)].filter((w) => has(said, w)).map((w) => said.indexOf(` ${plain(w).trim()}`));
  return IDEAS.map((idea, i) => {
    const [en, local] = [lists(idea.words), lists(t(idea.words))];
    const own = at([...en.own, ...local.own]);
    const common = at([...en.common, ...local.common]);
    if (!own.length && !common.length) return { idea, i, score: 0 };
    const first = Math.min(...own, ...common);
    return { idea, i, score: own.length + (common.length ? 0.4 : 0) + 0.5 * (1 - first / said.length) };
  })
    .filter((x) => x.score > 0)
    .sort((a, b) => b.score - a.score || a.i - b.i)
    .map((x) => x.idea);
}
