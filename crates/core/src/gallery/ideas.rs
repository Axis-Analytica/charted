//! Ready-made models for *Start from an idea*: what a café, a clinic or a charity keeps, as
//! tables, measures and a first page. None of them has data of its own; they are only ever
//! templates ([`super::template`]), put on tables that the user can change first and whose
//! rows are made up.
//!
//! Each is a schema in words, its measures and the handful of fields its page shows. The
//! pages are drawn alike ([`draft`]): this year's numbers beside last year's, the months,
//! what sells most, one more question, and a table. What they are called and which words lead
//! to them are the UI's (`ui/src/ideas/ideas.ts`), as they are translated.
//!
//! Amounts have no currency, as nobody knows yet which it is.

use charted_model::DataType;
use charted_schema::Schema;
use serde_json::json;

use super::draft::*;

/// A ready-made model.
pub struct Idea {
    /// What the UI and the API call it.
    pub id: &'static str,
    /// The page, and what is asked on it.
    page: &'static str,
    question: &'static str,
    /// Its tables, without the calendar every one has.
    schema: &'static str,
    /// Table, name, DAX, format and what it says. The first is what the page is about.
    measures: &'static [(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    )],
    /// The measures beside the first in the page's headline.
    headline: &'static [&'static str],
    slicer: Field,
    /// What the first measure is split by.
    most: (Field, &'static str),
    /// The other question: a field, a measure and a title.
    other: (Field, &'static str, &'static str),
    /// The table: its rows, its measures and its title.
    table: (Field, &'static [&'static str], &'static str),
}

type Field = (&'static str, &'static str);

const NUMBER: &str = "#,0";
const CENTS: &str = "#,0.00";
const SHARE: &str = "0%";
const TENTHS: &str = "#,0.0";

/// The calendar. Weekdays are in the order of the week.
const CALENDAR: &str = r#"CREATE TABLE "Date" (
  "Date" DATE PRIMARY KEY,
  "Year" INTEGER,
  "Quarter" VARCHAR(2),
  "Month" VARCHAR(12),
  "Month number" INTEGER,
  "Weekday" VARCHAR(12),
  "Weekday number" INTEGER
);
"#;

#[rustfmt::skip]
pub static IDEAS: &[Idea] = &[
    Idea {
        id: "cafe",
        page: "Café",
        question: "What sells, and when are we busy?",
        schema: r#"CREATE TABLE "Shop" (
  "Shop" VARCHAR(40) PRIMARY KEY CHECK ("Shop" IN ('Harbor Street', 'Station', 'Market Hall'))
);
CREATE TABLE "Menu item" (
  "Item" VARCHAR(40) PRIMARY KEY CHECK ("Item" IN ('Espresso', 'Tea', 'Croissant', 'Flat white', 'Banana bread', 'Lemonade', 'Granola', 'Soup of the day', 'Toasted sandwich', 'Big salad')),
  "Price" DECIMAL(8,2) CHECK ("Price" BETWEEN 2.5 AND 13)
);
CREATE TABLE "Sales" (
  "Sale ID" INTEGER PRIMARY KEY,
  "Date" DATE REFERENCES "Date" ("Date"),
  "Shop" VARCHAR(40) REFERENCES "Shop" ("Shop"),
  "Item" VARCHAR(40) REFERENCES "Menu item" ("Item"),
  "Part of day" VARCHAR(20) CHECK ("Part of day" IN ('Morning', 'Lunch', 'Afternoon', 'Evening')),
  "Quantity" INTEGER,
  "Amount" DECIMAL(10,2)
);
"#,
        measures: &[
            ("Sales", "Takings", "SUM ( Sales[Amount] )", NUMBER, "Everything sold."),
            ("Sales", "Items sold", "SUM ( Sales[Quantity] )", NUMBER, "How many drinks and dishes were sold."),
            ("Sales", "Average sale", "DIVIDE ( [Takings], COUNTROWS ( Sales ) )", CENTS, "What one sale brings in."),
        ],
        headline: &["Items sold", "Average sale"],
        slicer: ("Shop", "Shop"),
        most: (("Menu item", "Item"), "Takings by item"),
        other: (("Sales", "Part of day"), "Takings", "Takings by part of the day"),
        table: (("Shop", "Shop"), &["Items sold", "Average sale"], "Every shop"),
    },
    Idea {
        id: "salon",
        page: "Salon",
        question: "Which services bring people in, and who doesn't turn up?",
        schema: r#"CREATE TABLE "Service" (
  "Service" VARCHAR(40) PRIMARY KEY CHECK ("Service" IN ('Fringe trim', 'Beard trim', 'Kids'' cut', 'Blow-dry', 'Cut', 'Cut and blow-dry', 'Highlights', 'Full color')),
  "Price" DECIMAL(8,2) CHECK ("Price" BETWEEN 12 AND 140)
);
CREATE TABLE "Stylist" (
  "Stylist" VARCHAR(40) PRIMARY KEY CHECK ("Stylist" IN ('Maya', 'Jonas', 'Priya', 'Leo', 'Sofia'))
);
CREATE TABLE "Appointments" (
  "Appointment ID" INTEGER PRIMARY KEY,
  "Date" DATE REFERENCES "Date" ("Date"),
  "Service" VARCHAR(40) REFERENCES "Service" ("Service"),
  "Stylist" VARCHAR(40) REFERENCES "Stylist" ("Stylist"),
  "Booked through" VARCHAR(20) CHECK ("Booked through" IN ('Online', 'Phone', 'At the desk')),
  "Outcome" VARCHAR(20) CHECK ("Outcome" IN ('Came', 'Came again', 'Cancelled', 'Did not come')),
  "Amount" DECIMAL(10,2)
);
"#,
        measures: &[
            ("Appointments", "Takings", "CALCULATE ( SUM ( Appointments[Amount] ), Appointments[Outcome] IN { \"Came\", \"Came again\" } )", NUMBER, "What was paid for the appointments people came to."),
            ("Appointments", "Booked", "COUNTROWS ( Appointments )", NUMBER, "Every appointment that was made."),
            ("Appointments", "Didn't come", "DIVIDE ( CALCULATE ( [Booked], Appointments[Outcome] = \"Did not come\" ), [Booked] )", SHARE, "The share of appointments where nobody came and nobody called."),
        ],
        headline: &["Booked", "Didn't come"],
        slicer: ("Stylist", "Stylist"),
        most: (("Service", "Service"), "Takings by service"),
        other: (("Appointments", "Booked through"), "Booked", "How people book"),
        table: (("Stylist", "Stylist"), &["Booked", "Didn't come"], "Every stylist"),
    },
    Idea {
        id: "clinic",
        page: "Clinic",
        question: "Are people seen soon enough, and how many miss their appointment?",
        schema: r#"CREATE TABLE "Visit type" (
  "Visit type" VARCHAR(40) PRIMARY KEY CHECK ("Visit type" IN ('Prescription', 'Vaccination', 'Follow-up', 'Check-up', 'First visit', 'Treatment')),
  "Price" DECIMAL(8,2) CHECK ("Price" BETWEEN 20 AND 180)
);
CREATE TABLE "Practitioner" (
  "Practitioner" VARCHAR(40) PRIMARY KEY CHECK ("Practitioner" IN ('Dr. Averne', 'Dr. Tolmick', 'Dr. Ossery', 'Nurse Pellam'))
);
CREATE TABLE "Appointments" (
  "Appointment ID" INTEGER PRIMARY KEY,
  "Date" DATE REFERENCES "Date" ("Date"),
  "Booked date" DATE,
  "Visit type" VARCHAR(40) REFERENCES "Visit type" ("Visit type"),
  "Practitioner" VARCHAR(40) REFERENCES "Practitioner" ("Practitioner"),
  "Outcome" VARCHAR(20) CHECK ("Outcome" IN ('Attended', 'Seen late', 'Cancelled', 'Missed')),
  "Amount" DECIMAL(10,2)
);
"#,
        measures: &[
            ("Appointments", "Appointments made", "COUNTROWS ( Appointments )", NUMBER, "Every appointment, whether or not the patient came."),
            ("Appointments", "Missed", "DIVIDE ( CALCULATE ( [Appointments made], Appointments[Outcome] = \"Missed\" ), [Appointments made] )", SHARE, "The share of appointments the patient missed."),
            ("Appointments", "Days waited", "AVERAGEX ( Appointments, DATEDIFF ( Appointments[Booked date], Appointments[Date], DAY ) )", TENTHS, "The days from booking to the appointment, on average."),
            ("Appointments", "Income", "CALCULATE ( SUM ( Appointments[Amount] ), Appointments[Outcome] IN { \"Attended\", \"Seen late\" } )", NUMBER, "What the appointments that were kept bring in."),
        ],
        headline: &["Missed", "Days waited", "Income"],
        slicer: ("Practitioner", "Practitioner"),
        most: (("Visit type", "Visit type"), "Appointments by type of visit"),
        other: (("Appointments", "Outcome"), "Appointments made", "What became of them"),
        table: (("Practitioner", "Practitioner"), &["Missed", "Days waited"], "Every practitioner"),
    },
    Idea {
        id: "gym",
        page: "Gym",
        question: "Which classes fill up, and do members keep coming?",
        schema: r#"CREATE TABLE "Class" (
  "Class" VARCHAR(40) PRIMARY KEY CHECK ("Class" IN ('Free weights', 'Yoga', 'Spin', 'Pilates', 'Boxing', 'Strength', 'Swimming'))
);
CREATE TABLE "Member" (
  "Member ID" INTEGER PRIMARY KEY,
  "Member name" VARCHAR(60),
  "Membership" VARCHAR(20) CHECK ("Membership" IN ('Monthly', 'Yearly', 'Student', 'Day pass')),
  "Found us through" VARCHAR(20) CHECK ("Found us through" IN ('A friend', 'Search', 'Walked past', 'Social media'))
);
CREATE TABLE "Visits" (
  "Visit ID" INTEGER PRIMARY KEY,
  "Date" DATE REFERENCES "Date" ("Date"),
  "Member ID" INTEGER REFERENCES "Member" ("Member ID"),
  "Class" VARCHAR(40) REFERENCES "Class" ("Class"),
  "Part of day" VARCHAR(20) CHECK ("Part of day" IN ('Evening', 'Morning', 'Lunch', 'Afternoon')),
  "Minutes" INTEGER CHECK ("Minutes" BETWEEN 25 AND 110)
);
"#,
        measures: &[
            ("Visits", "Times visited", "COUNTROWS ( Visits )", NUMBER, "Every visit, to a class or on one's own."),
            ("Visits", "Members who came", "DISTINCTCOUNT ( Visits[Member ID] )", NUMBER, "How many different members came at least once."),
            ("Visits", "Visits per member", "DIVIDE ( [Times visited], [Members who came] )", TENTHS, "How often a member who came did so."),
            ("Visits", "Minutes per visit", "AVERAGE ( Visits[Minutes] )", NUMBER, "How long a visit lasts on average."),
        ],
        headline: &["Members who came", "Visits per member", "Minutes per visit"],
        slicer: ("Member", "Membership"),
        most: (("Class", "Class"), "Visits by class"),
        other: (("Visits", "Part of day"), "Times visited", "Visits by part of the day"),
        table: (("Member", "Membership"), &["Members who came", "Visits per member"], "Every kind of membership"),
    },
    Idea {
        id: "trades",
        page: "Jobs",
        question: "Which jobs are worth taking?",
        schema: r#"CREATE TABLE "Job type" (
  "Job type" VARCHAR(40) PRIMARY KEY CHECK ("Job type" IN ('Call-out', 'Small repair', 'Service visit', 'Installation', 'Emergency', 'Renovation'))
);
CREATE TABLE "Team" (
  "Team" VARCHAR(40) PRIMARY KEY CHECK ("Team" IN ('Blue van', 'Red van', 'Green van', 'White van'))
);
CREATE TABLE "Jobs" (
  "Job ID" INTEGER PRIMARY KEY,
  "Date" DATE REFERENCES "Date" ("Date"),
  "Job type" VARCHAR(40) REFERENCES "Job type" ("Job type"),
  "Team" VARCHAR(40) REFERENCES "Team" ("Team"),
  "Found us through" VARCHAR(20) CHECK ("Found us through" IN ('Recommended', 'Returning customer', 'Search', 'The van')),
  "Hours" DECIMAL(6,2) CHECK ("Hours" BETWEEN 1 AND 12),
  "Materials cost" DECIMAL(10,2),
  "Amount" DECIMAL(10,2) CHECK ("Amount" BETWEEN 90 AND 2400)
);
"#,
        measures: &[
            ("Jobs", "Invoiced", "SUM ( Jobs[Amount] )", NUMBER, "What customers were billed."),
            ("Jobs", "Jobs done", "COUNTROWS ( Jobs )", NUMBER, "How many jobs there were."),
            ("Jobs", "Left after materials", "[Invoiced] - SUM ( Jobs[Materials cost] )", NUMBER, "What is left of the bill once the materials are paid."),
            ("Jobs", "Earned per hour", "DIVIDE ( [Left after materials], SUM ( Jobs[Hours] ) )", CENTS, "What is left after materials for each hour on the job."),
        ],
        headline: &["Jobs done", "Left after materials", "Earned per hour"],
        slicer: ("Team", "Team"),
        most: (("Job type", "Job type"), "Invoiced by type of job"),
        other: (("Jobs", "Found us through"), "Jobs done", "Where the jobs come from"),
        table: (("Team", "Team"), &["Jobs done", "Earned per hour"], "Every team"),
    },
    Idea {
        id: "subscriptions",
        page: "Subscriptions",
        question: "Is the income that comes back every month growing, and why do people leave?",
        schema: r#"CREATE TABLE "Plan" (
  "Plan" VARCHAR(20) PRIMARY KEY CHECK ("Plan" IN ('Starter', 'Team', 'Business')),
  "Price" DECIMAL(8,2) CHECK ("Price" BETWEEN 9 AND 79)
);
CREATE TABLE "Subscriptions" (
  "Subscription ID" INTEGER PRIMARY KEY,
  "Start date" DATE REFERENCES "Date" ("Date"),
  "Cancelled date" DATE,
  "Cancel reason" VARCHAR(40),
  "Plan" VARCHAR(20) REFERENCES "Plan" ("Plan"),
  "Found us through" VARCHAR(20) CHECK ("Found us through" IN ('Search', 'A friend', 'An article', 'An ad'))
);
"#,
        measures: &[
            ("Subscriptions", "Monthly income", "VAR LastDay = MAX ( 'Date'[Date] )\nRETURN\n    CALCULATE (\n        SUMX ( Subscriptions, RELATED ( Plan[Price] ) ),\n        ALL ( 'Date' ),\n        Subscriptions[Start date] <= LastDay,\n        ISBLANK ( Subscriptions[Cancelled date] ) || Subscriptions[Cancelled date] > LastDay\n    )", NUMBER, "What the subscriptions running at the end of the time shown pay each month."),
            ("Subscriptions", "Running", "VAR LastDay = MAX ( 'Date'[Date] )\nRETURN\n    CALCULATE (\n        COUNTROWS ( Subscriptions ),\n        ALL ( 'Date' ),\n        Subscriptions[Start date] <= LastDay,\n        ISBLANK ( Subscriptions[Cancelled date] ) || Subscriptions[Cancelled date] > LastDay\n    )", NUMBER, "The subscriptions running at the end of the time shown."),
            ("Subscriptions", "New", "COUNTROWS ( Subscriptions )", NUMBER, "The subscriptions that started in the time shown."),
            ("Subscriptions", "Cancelled", "VAR FirstDay = MIN ( 'Date'[Date] )\nVAR LastDay = MAX ( 'Date'[Date] )\nRETURN\n    CALCULATE (\n        COUNTROWS ( Subscriptions ),\n        ALL ( 'Date' ),\n        Subscriptions[Cancelled date] >= FirstDay,\n        Subscriptions[Cancelled date] <= LastDay\n    )", NUMBER, "The subscriptions that ended in the time shown, whenever they started."),
        ],
        headline: &["Running", "New", "Cancelled"],
        slicer: ("Subscriptions", "Found us through"),
        most: (("Plan", "Plan"), "Monthly income by plan"),
        other: (("Subscriptions", "Cancel reason"), "Cancelled", "Why people cancel"),
        table: (("Subscriptions", "Found us through"), &["New", "Cancelled"], "Where they found us"),
    },
    Idea {
        id: "stays",
        page: "Bookings",
        question: "Which places are booked, and through whom?",
        schema: r#"CREATE TABLE "Property" (
  "Property" VARCHAR(40) PRIMARY KEY CHECK ("Property" IN ('Garden Room', 'Attic', 'Courtyard', 'Lake Cabin', 'Old Mill', 'Boathouse')),
  "Price" DECIMAL(8,2) CHECK ("Price" BETWEEN 70 AND 260)
);
CREATE TABLE "Bookings" (
  "Booking ID" INTEGER PRIMARY KEY,
  "Arrival date" DATE REFERENCES "Date" ("Date"),
  "Property" VARCHAR(40) REFERENCES "Property" ("Property"),
  "Booked through" VARCHAR(20) CHECK ("Booked through" IN ('Booking site', 'Our website', 'Phone', 'Been before')),
  "Guests" INTEGER CHECK ("Guests" BETWEEN 1 AND 5),
  "Nights" INTEGER,
  "Amount" DECIMAL(10,2)
);
"#,
        measures: &[
            ("Bookings", "Income", "SUM ( Bookings[Amount] )", NUMBER, "What guests paid for their stays."),
            ("Bookings", "Nights booked", "SUM ( Bookings[Nights] )", NUMBER, "The nights of all bookings."),
            ("Bookings", "Income per night", "DIVIDE ( [Income], [Nights booked] )", NUMBER, "What a booked night brings in."),
            ("Bookings", "Nights per stay", "AVERAGE ( Bookings[Nights] )", TENTHS, "How long guests stay on average."),
        ],
        headline: &["Nights booked", "Income per night", "Nights per stay"],
        slicer: ("Property", "Property"),
        most: (("Property", "Property"), "Income by place"),
        other: (("Bookings", "Booked through"), "Income", "How guests book"),
        table: (("Property", "Property"), &["Nights booked", "Income per night"], "Every place"),
    },
    Idea {
        id: "agency",
        page: "Client work",
        question: "Where do our hours go, and which are paid for?",
        schema: r#"CREATE TABLE "Client" (
  "Client" VARCHAR(40) PRIMARY KEY CHECK ("Client" IN ('Alderbrook', 'Finchley & Moss', 'Larkspur', 'Northwick', 'Pebblestone', 'Tamarind', 'Underhill', 'Wexcombe'))
);
CREATE TABLE "Role" (
  "Role" VARCHAR(40) PRIMARY KEY CHECK ("Role" IN ('Junior', 'Designer', 'Consultant', 'Partner')),
  "Price" DECIMAL(8,2) CHECK ("Price" BETWEEN 60 AND 190)
);
CREATE TABLE "Time" (
  "Entry ID" INTEGER PRIMARY KEY,
  "Date" DATE REFERENCES "Date" ("Date"),
  "Client" VARCHAR(40) REFERENCES "Client" ("Client"),
  "Role" VARCHAR(40) REFERENCES "Role" ("Role"),
  "Work" VARCHAR(20) CHECK ("Work" IN ('Project', 'Meetings', 'Changes', 'Travel')),
  "Billable" VARCHAR(20) CHECK ("Billable" IN ('Yes', 'No')),
  "Hours" DECIMAL(6,2) CHECK ("Hours" BETWEEN 0.5 AND 8)
);
"#,
        measures: &[
            ("Time", "Fees", "SUMX (\n    FILTER ( 'Time', 'Time'[Billable] = \"Yes\" ),\n    'Time'[Hours] * RELATED ( 'Role'[Price] )\n)", NUMBER, "The hours that are billed, at the price of who worked them."),
            ("Time", "Hours worked", "SUM ( 'Time'[Hours] )", NUMBER, "All hours written down."),
            ("Time", "Hours billed", "DIVIDE ( CALCULATE ( [Hours worked], 'Time'[Billable] = \"Yes\" ), [Hours worked] )", SHARE, "The share of the hours a client pays for."),
            ("Time", "Fees per hour", "DIVIDE ( [Fees], [Hours worked] )", NUMBER, "What an hour brings in, those nobody pays for included."),
        ],
        headline: &["Hours worked", "Hours billed", "Fees per hour"],
        slicer: ("Role", "Role"),
        most: (("Client", "Client"), "Fees by client"),
        other: (("Time", "Work"), "Hours worked", "What the hours go to"),
        table: (("Client", "Client"), &["Hours worked", "Hours billed"], "Every client"),
    },
    Idea {
        id: "charity",
        page: "Donations",
        question: "Who gives, and what moves them to?",
        schema: r#"CREATE TABLE "Appeal" (
  "Appeal" VARCHAR(40) PRIMARY KEY CHECK ("Appeal" IN ('Winter shelter', 'School meals', 'Spring run', 'Clean water', 'General fund'))
);
CREATE TABLE "Supporter" (
  "Supporter ID" INTEGER PRIMARY KEY,
  "Supporter name" VARCHAR(60),
  "City" VARCHAR(60),
  "Gives" VARCHAR(20) CHECK ("Gives" IN ('Once', 'Monthly', 'Yearly'))
);
CREATE TABLE "Donations" (
  "Donation ID" INTEGER PRIMARY KEY,
  "Date" DATE REFERENCES "Date" ("Date"),
  "Appeal" VARCHAR(40) REFERENCES "Appeal" ("Appeal"),
  "Supporter ID" INTEGER REFERENCES "Supporter" ("Supporter ID"),
  "Given by" VARCHAR(20) CHECK ("Given by" IN ('Card', 'Bank transfer', 'Event', 'Cash')),
  "Amount" DECIMAL(10,2) CHECK ("Amount" BETWEEN 5 AND 220)
);
"#,
        measures: &[
            ("Donations", "Given", "SUM ( Donations[Amount] )", NUMBER, "All donations added up."),
            ("Donations", "Gifts", "COUNTROWS ( Donations )", NUMBER, "How many donations there were."),
            ("Donations", "People who gave", "DISTINCTCOUNT ( Donations[Supporter ID] )", NUMBER, "How many different supporters gave at least once."),
            ("Donations", "Average gift", "DIVIDE ( [Given], [Gifts] )", CENTS, "What one donation is on average."),
        ],
        headline: &["Gifts", "People who gave", "Average gift"],
        slicer: ("Supporter", "Gives"),
        most: (("Appeal", "Appeal"), "Given by appeal"),
        other: (("Donations", "Given by"), "Given", "How people give"),
        table: (("Supporter", "Gives"), &["Gifts", "Average gift"], "How often they give"),
    },
    Idea {
        id: "deliveries",
        page: "Deliveries",
        question: "Do deliveries arrive in time, and where don't they?",
        schema: r#"CREATE TABLE "Depot" (
  "Depot" VARCHAR(40) PRIMARY KEY CHECK ("Depot" IN ('North', 'South', 'East', 'West'))
);
CREATE TABLE "Deliveries" (
  "Delivery ID" INTEGER PRIMARY KEY,
  "Date" DATE REFERENCES "Date" ("Date"),
  "Depot" VARCHAR(40) REFERENCES "Depot" ("Depot"),
  "Vehicle" VARCHAR(20) CHECK ("Vehicle" IN ('Van', 'Truck', 'Cargo bike')),
  "Service" VARCHAR(20) CHECK ("Service" IN ('Standard', 'Next day', 'Same day')),
  "Parcels" INTEGER CHECK ("Parcels" BETWEEN 1 AND 30),
  "Hours allowed" DECIMAL(6,2),
  "Hours taken" DECIMAL(6,2)
);
"#,
        measures: &[
            ("Deliveries", "Delivered", "COUNTROWS ( Deliveries )", NUMBER, "How many deliveries were made."),
            ("Deliveries", "In time", "DIVIDE (\n    COUNTROWS ( FILTER ( Deliveries, Deliveries[Hours taken] <= Deliveries[Hours allowed] ) ),\n    COUNTROWS ( Deliveries )\n)", SHARE, "The share that took no longer than promised."),
            ("Deliveries", "Parcels delivered", "SUM ( Deliveries[Parcels] )", NUMBER, "The parcels of all deliveries."),
            ("Deliveries", "Typical hours", "MEDIAN ( Deliveries[Hours taken] )", TENTHS, "Half of the deliveries took less time than this."),
        ],
        headline: &["In time", "Parcels delivered", "Typical hours"],
        slicer: ("Depot", "Depot"),
        most: (("Deliveries", "Service"), "Deliveries by service"),
        other: (("Deliveries", "Vehicle"), "Delivered", "Deliveries by vehicle"),
        table: (("Depot", "Depot"), &["In time", "Typical hours"], "Every depot"),
    },
    Idea {
        id: "courses",
        page: "Courses",
        question: "Which courses fill up, and who finishes them?",
        schema: r#"CREATE TABLE "Course" (
  "Course" VARCHAR(40) PRIMARY KEY CHECK ("Course" IN ('Evening Spanish', 'Drawing', 'Bookkeeping', 'Photography', 'Web design', 'Project management')),
  "Price" DECIMAL(8,2) CHECK ("Price" BETWEEN 90 AND 620)
);
CREATE TABLE "Enrollments" (
  "Enrollment ID" INTEGER PRIMARY KEY,
  "Date" DATE REFERENCES "Date" ("Date"),
  "Course" VARCHAR(40) REFERENCES "Course" ("Course"),
  "Taught" VARCHAR(20) CHECK ("Taught" IN ('In the classroom', 'Online', 'Both')),
  "Found us through" VARCHAR(20) CHECK ("Found us through" IN ('Search', 'A friend', 'An employer', 'A flyer')),
  "Result" VARCHAR(20) CHECK ("Result" IN ('Finished', 'With distinction', 'Dropped out')),
  "Amount" DECIMAL(10,2)
);
"#,
        measures: &[
            ("Enrollments", "Income", "SUM ( Enrollments[Amount] )", NUMBER, "What students paid."),
            ("Enrollments", "Students enrolled", "COUNTROWS ( Enrollments )", NUMBER, "How many places were taken."),
            ("Enrollments", "Dropped out", "DIVIDE ( CALCULATE ( [Students enrolled], Enrollments[Result] = \"Dropped out\" ), [Students enrolled] )", SHARE, "The share of students who didn't finish."),
        ],
        headline: &["Students enrolled", "Dropped out"],
        slicer: ("Enrollments", "Taught"),
        most: (("Course", "Course"), "Income by course"),
        other: (("Enrollments", "Found us through"), "Students enrolled", "Where students come from"),
        table: (("Course", "Course"), &["Students enrolled", "Dropped out"], "Every course"),
    },
    Idea {
        id: "factory",
        page: "Production",
        question: "How much do we make, and what goes to waste?",
        schema: r#"CREATE TABLE "Machine" (
  "Machine" VARCHAR(40) PRIMARY KEY CHECK ("Machine" IN ('Press 1', 'Press 2', 'Cutter', 'Oven', 'Packing line'))
);
CREATE TABLE "Product" (
  "Product" VARCHAR(40) PRIMARY KEY CHECK ("Product" IN ('Small box', 'Large box', 'Lid', 'Tray', 'Insert', 'Display stand'))
);
CREATE TABLE "Runs" (
  "Run ID" INTEGER PRIMARY KEY,
  "Date" DATE REFERENCES "Date" ("Date"),
  "Machine" VARCHAR(40) REFERENCES "Machine" ("Machine"),
  "Product" VARCHAR(40) REFERENCES "Product" ("Product"),
  "Shift" VARCHAR(20) CHECK ("Shift" IN ('Day', 'Evening', 'Night')),
  "Pieces made" INTEGER,
  "Pieces scrapped" INTEGER,
  "Minutes stopped" INTEGER CHECK ("Minutes stopped" BETWEEN 0 AND 45),
  "Stop reason" VARCHAR(40)
);
"#,
        measures: &[
            ("Runs", "Made", "SUM ( Runs[Pieces made] )", NUMBER, "All pieces that came off the machines."),
            ("Runs", "Scrapped", "DIVIDE ( SUM ( Runs[Pieces scrapped] ), [Made] )", "0.0%", "The share of the pieces that couldn't be used."),
            ("Runs", "Hours stopped", "DIVIDE ( SUM ( Runs[Minutes stopped] ), 60 )", NUMBER, "How long the machines stood still."),
            ("Runs", "Made per run", "DIVIDE ( [Made], COUNTROWS ( Runs ) )", NUMBER, "What one run makes on average."),
        ],
        headline: &["Scrapped", "Hours stopped", "Made per run"],
        slicer: ("Machine", "Machine"),
        most: (("Product", "Product"), "Pieces by product"),
        other: (("Runs", "Stop reason"), "Hours stopped", "Why the machines stop"),
        table: (("Machine", "Machine"), &["Scrapped", "Hours stopped"], "Every machine"),
    },
];

/// The ready-made model with this id, if it is one.
pub fn idea(id: &str) -> Option<&'static Idea> {
    IDEAS.iter().find(|i| i.id == id)
}

impl Idea {
    /// Its tables, to start from and to edit.
    pub fn schema_text(&self) -> String {
        [CALENDAR, self.schema].concat()
    }

    /// Its model and its page, without any rows.
    pub fn draft(&self) -> Draft {
        let mut d = Draft::new(self.id, self.page, self.question);
        tables(&mut d, &charted_schema::read(&self.schema_text()).schema);
        for (table, name, dax, format, says) in self.measures {
            d.measure(table, name, dax, format, says);
        }
        let (home, main, ..) = self.measures[0];
        let before = format!("{main} last year");
        let change = format!("{main} change");
        d.measure(
            home,
            &before,
            &format!("CALCULATE ( [{main}], SAMEPERIODLASTYEAR ( 'Date'[Date] ) )"),
            NUMBER,
            "The same a year earlier.",
        );
        d.measure(
            home,
            &change,
            &format!("DIVIDE ( [{main}] - [{before}], [{before}] )"),
            CHANGE,
            "How much it grew or fell from a year earlier.",
        );
        self.page(&mut d, main, &before, &change);
        d
    }

    fn page(&self, d: &mut Draft, main: &str, before: &str, change: &str) {
        let (left, width, gap) = (24.0, 1232.0, 32.0);
        let wide = 742.0;
        let narrow = width - wide - gap;
        let at = |f: Field| d.col(f.0, f.1);
        let (now, then) = (d.named(main, "This year"), d.named(before, "Last year"));
        let mut numbers = vec![
            headline(d.m(main)),
            headline(d.named(change, "vs last year")).good(Good::Up),
        ];
        numbers.extend(self.headline.iter().map(|m| headline(d.m(m))));

        let bars = |place: At, field: Field, measure: &str, text: &str, under: &str| {
            let mut v = visual(
                "barChart",
                place,
                json!({ "category": [at(field)], "values": [d.m(measure)] }),
                json!({
                    "title": title(text, under),
                    "legend": { "show": false },
                    "valueAxis": { "show": false, "gridlines": false },
                    "dataLabels": { "show": true },
                }),
            );
            v["sort"] = json!({ "role": "values", "index": 0, "descending": true });
            v
        };
        let (rows, measures, of) = self.table;
        let mut columns = vec![at(rows), d.m(main), d.named(change, "vs last year")];
        columns.extend(measures.iter().map(|m| d.m(m)));
        let each = (wide - 200.0) / (columns.len() - 1) as f64;
        let formats: serde_json::Map<String, serde_json::Value> = (columns.iter().enumerate())
            .map(|(i, c)| {
                let wide = if i == 0 { 190.0 } else { each.floor() };
                (Draft::key(c), json!({ "width": wide }))
            })
            .collect();
        let mut table = visual(
            "table",
            (left, 462.0, wide, 238.0),
            json!({ "columns": columns }),
            json!({
                "title": title(of, "This year, the largest first"),
                "grid": { "rowPadding": 4 },
                "totals": { "show": true },
                "columnFormats": formats,
            }),
        );
        table["sort"] = json!({ "role": "columns", "index": 1, "descending": true });
        let (most, other) = (self.most, self.other);
        let visuals = vec![
            heading(
                (left, 18.0, 980.0, 62.0),
                self.question,
                "This year against last year",
            ),
            dropdown(
                d,
                (left + width - 200.0, 18.0, 200.0, 62.0),
                self.slicer.0,
                self.slicer.1,
            ),
            headlines((left, 92.0, width, 84.0), numbers),
            visual(
                "lineChart",
                (left, 196.0, wide, 250.0),
                json!({ "category": [d.col("Date", "Month")], "values": [now, then] }),
                json!({
                    "title": title(&format!("{main} by month"), "This year and last year"),
                    "legend": { "position": "topRight" },
                    "lines": { "width": 3 },
                    "valueAxis": { "min": "0" },
                    "pointColors": { (Draft::key(&then)): GREY },
                }),
            ),
            bars(
                (left + wide + gap, 196.0, narrow, 250.0),
                most.0,
                main,
                most.1,
                "This year",
            ),
            table,
            bars(
                (left + wide + gap, 462.0, narrow, 238.0),
                other.0,
                other.1,
                other.2,
                "This year",
            ),
        ];
        // A whole year: see `template::create`.
        let year = vec![(d.col("Date", "Year"), is("2025"))];
        d.page(self.page, year, visuals);
    }
}

/// The schema's tables and relationships, as a model has them.
fn tables(d: &mut Draft, schema: &Schema) {
    for t in &schema.tables {
        let columns = (t.columns.iter())
            .map(|c| column(c, t.key.contains(&c.name)))
            .collect();
        d.table(&t.name, &t.name, "", columns);
        let made = d.model.tables.last_mut().expect("the table");
        made.is_date_table = made.name == "Date";
        // Months in the order of the year, days in that of the week.
        for of in ["Month", "Weekday"] {
            let Some(by) = made.column_by_name(&format!("{of} number")) else {
                continue;
            };
            let by = by.id.clone();
            for c in &mut made.columns {
                if c.name == of {
                    c.sort_by = Some(by.clone());
                } else if c.id == by {
                    c.hidden = true;
                }
            }
        }
    }
    for r in &schema.relationships {
        let (from, to) = (
            (r.from_table.as_str(), r.from_column.as_str()),
            (r.to_table.as_str(), r.to_column.as_str()),
        );
        d.relate(from, to, r.active);
    }
}

/// What a column of a schema is in a model: its name says whether it is added up.
fn column(c: &charted_schema::SchemaColumn, key: bool) -> Col {
    let meaning = charted_schema::meaning(&c.name);
    let name = c.name.as_str();
    let col = match c.data_type {
        DataType::Int64 if key || meaning.is_label || meaning.calendar.is_some() => label(name),
        DataType::Int64 => whole(name),
        DataType::Double | DataType::Decimal => amount(name, c.data_type),
        DataType::Date => date(name),
        _ => text(name),
    };
    if key { col.key() } else { col }
}
