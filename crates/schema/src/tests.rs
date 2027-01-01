use std::collections::{HashMap, HashSet};

use charted_model::DataType::{
    self, Binary, Boolean, Date, DateTime, DateTimeTz, Decimal, Double, Int64, Time,
};

use super::*;
use crate::rows::{Cell, Rows, last_day, make};
use charted_samplegen::calendar::civil_from_days as civil;

/// 2026-12-25.
const TODAY: i64 = 20_812;
const TEXT: DataType = DataType::String;

fn clean(text: &str) -> Schema {
    let r = read(text);
    let said: Vec<String> = r
        .messages
        .iter()
        .map(|m| format!("{:?} {}", m.line, m.text))
        .collect();
    assert!(said.is_empty(), "{said:#?}");
    r.schema.check().unwrap();
    r.schema
}

/// `line: text` of each message.
fn said(r: &SchemaRead) -> Vec<String> {
    (r.messages.iter())
        .map(|m| match m.line {
            Some(l) => format!("{l}: {}", m.text),
            None => m.text.clone(),
        })
        .collect()
}

fn types(s: &Schema, table: &str) -> Vec<(String, DataType)> {
    (s.table(table).unwrap().columns.iter())
        .map(|c| (c.name.clone(), c.data_type))
        .collect()
}

fn links(s: &Schema) -> Vec<String> {
    (s.relationships.iter())
        .map(|r| {
            format!(
                "{}.{} -> {}.{}{}",
                r.from_table,
                r.from_column,
                r.to_table,
                r.to_column,
                if r.guessed { " ?" } else { "" }
            )
        })
        .collect()
}

const POSTGRES: &str = r#"
-- Written by pg_dump
SET statement_timeout = 0;
CREATE TABLE public.customers (
    customer_id integer NOT NULL,
    "Full Name" character varying(80) NOT NULL,
    status text DEFAULT 'new'::text NOT NULL,
    joined timestamp without time zone DEFAULT now(),
    seen timestamp(3) with time zone,
    tags text[],
    ratio double precision,
    CONSTRAINT status_check CHECK ((status = ANY (ARRAY['new'::text, 'active'::text, 'gone'::text])))
);
/* orders /* nested */ still a comment */
CREATE TABLE IF NOT EXISTS public.orders (
    id bigserial PRIMARY KEY,
    customer_id integer,
    ordered_on date NOT NULL,
    total numeric(12,2) CHECK (total >= 0),
    note text DEFAULT $$it's; (fine$$
);
ALTER TABLE ONLY public.customers ADD CONSTRAINT customers_pkey PRIMARY KEY (customer_id);
ALTER TABLE ONLY public.orders
    ADD CONSTRAINT orders_customer_fkey FOREIGN KEY (customer_id) REFERENCES public.customers(customer_id) ON DELETE CASCADE;
CREATE INDEX orders_on ON public.orders USING btree (ordered_on);
"#;

#[test]
fn reads_postgresql() {
    let r = read(POSTGRES);
    assert_eq!(
        said(&r),
        ["3: Left out, as they don't define tables: SET, CREATE INDEX."]
    );
    assert!(r.messages.iter().all(|m| !m.problem));
    let s = r.schema;
    s.check().unwrap();
    assert_eq!(
        types(&s, "customers"),
        [
            ("customer_id".into(), Int64),
            ("Full Name".into(), TEXT),
            ("status".into(), TEXT),
            ("joined".into(), DateTime),
            ("seen".into(), DateTimeTz),
            ("tags".into(), TEXT),
            ("ratio".into(), Double),
        ]
    );
    let c = s.table("customers").unwrap();
    assert_eq!(c.schema.as_deref(), Some("public"));
    assert_eq!(c.key, ["customer_id"]);
    assert_eq!(
        c.column("status").unwrap().values,
        ["new", "active", "gone"]
    );
    assert_eq!(
        c.column("full name").unwrap().sql_type,
        "character varying(80)"
    );
    assert!(c.column("Full Name").unwrap().required && !c.column("joined").unwrap().required);
    assert_eq!(s.table("orders").unwrap().key, ["id"]);
    assert_eq!(types(&s, "orders")[3].1, Decimal);
    assert_eq!(links(&s), ["orders.customer_id -> customers.customer_id"]);
}

#[test]
fn reads_sql_server() {
    let s = clean(
        "CREATE TABLE [dbo].[Dim Product](\n\
         \t[ProductKey] [int] IDENTITY(1,1) NOT NULL,\n\
         \t[Name]] odd] [nvarchar](50) COLLATE Latin1_General_CI_AS NULL,\n\
         \t[ListPrice] [money] NULL,\n\
         \t[Active] [bit] NOT NULL,\n\
         \t[RowId] [uniqueidentifier] NOT NULL,\n\
         \t[Changed] [datetime2](7) NOT NULL,\n\
         \t[Photo] [varbinary](max) NULL,\n\
         CONSTRAINT [PK_P] PRIMARY KEY CLUSTERED ([ProductKey] ASC) WITH (PAD_INDEX = OFF) ON [PRIMARY]\n\
         ) ON [PRIMARY]\n\
         GO\n\
         CREATE TABLE [dbo].[Fact Sales](\n\
         \t[SaleId] [bigint] NOT NULL PRIMARY KEY,\n\
         \t[ProductKey] [int] NOT NULL,\n\
         \t[Quantity] [smallint] NOT NULL,\n\
         INDEX [IX] ([ProductKey])\n\
         )\n\
         GO\n\
         ALTER TABLE [dbo].[Fact Sales]  WITH CHECK ADD  CONSTRAINT [FK_P] FOREIGN KEY([ProductKey])\n\
         REFERENCES [dbo].[Dim Product] ([ProductKey])\n\
         GO\n\
         ALTER TABLE [dbo].[Fact Sales] ADD CONSTRAINT [DF_Q] DEFAULT ((1)) FOR [Quantity]\n\
         GO\n",
    );
    assert_eq!(
        types(&s, "Dim Product")
            .iter()
            .map(|c| c.1)
            .collect::<Vec<_>>(),
        [Int64, TEXT, Decimal, Boolean, TEXT, DateTime, Binary]
    );
    assert_eq!(s.tables[0].columns[1].name, "Name] odd");
    assert_eq!(s.tables[0].schema.as_deref(), Some("dbo"));
    assert_eq!(s.tables[1].columns.len(), 3);
    assert_eq!(
        links(&s),
        ["Fact Sales.ProductKey -> Dim Product.ProductKey"]
    );
}

#[test]
fn reads_mysql() {
    let s = clean(
        "CREATE TABLE `users` (\n\
         `id` int unsigned NOT NULL AUTO_INCREMENT COMMENT 'it\\'s the primary key, (really)',\n\
         `email` varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL,\n\
         `admin` tinyint(1) DEFAULT '0', # yes or no\n\
         `level` enum('low','high') NOT NULL,\n\
         `key` varchar(20) DEFAULT NULL,\n\
         PRIMARY KEY (`id`),\n\
         UNIQUE KEY `u_email` (`email`),\n\
         KEY `k` (`level`, `key`(10))\n\
         ) ENGINE=InnoDB AUTO_INCREMENT=7 DEFAULT CHARSET=utf8mb4;\n\
         CREATE TABLE posts (id int PRIMARY KEY, user_id int unsigned, key varchar(20), \
         CONSTRAINT fk FOREIGN KEY (user_id) REFERENCES `users` (id));\n",
    );
    let u = s.table("users").unwrap();
    assert_eq!(
        u.columns.iter().map(|c| c.data_type).collect::<Vec<_>>(),
        [Int64, TEXT, Boolean, TEXT, TEXT]
    );
    assert_eq!(u.key, ["id"]);
    assert!(u.column("email").unwrap().unique);
    assert_eq!(u.column("level").unwrap().values, ["low", "high"]);
    // A column can be called key.
    assert_eq!(s.table("posts").unwrap().columns.len(), 3);
    assert_eq!(links(&s), ["posts.user_id -> users.id"]);
}

#[test]
fn reads_snowflake() {
    let s = clean(
        "create or replace TRANSIENT TABLE ANALYTICS.CORE.DIM_STORE cluster by (STORE_ID) (\n\
         STORE_ID NUMBER(38,0) NOT NULL autoincrement start 1 increment 1 noorder,\n\
         OPENED TIMESTAMP_NTZ(9),\n\
         SEEN TIMESTAMP_TZ(9),\n\
         AREA NUMBER(10,2) WITH TAG (x = 'y'),\n\
         HEADCOUNT NUMBER,\n\
         DETAILS VARIANT,\n\
         constraint pk primary key (STORE_ID) rely\n);"
            .replace(" cluster by (STORE_ID)", "")
            .as_str(),
    );
    let t = &s.tables[0];
    assert_eq!(
        (t.database.as_deref(), t.schema.as_deref(), t.name.as_str()),
        (Some("ANALYTICS"), Some("CORE"), "DIM_STORE")
    );
    assert_eq!(
        t.columns.iter().map(|c| c.data_type).collect::<Vec<_>>(),
        [Int64, DateTime, DateTimeTz, Decimal, Int64, TEXT]
    );
    assert_eq!(t.key, ["STORE_ID"]);
}

#[test]
fn says_what_it_cannot_read_and_where() {
    let r = read(
        "CREATE TABLE a (\n\
         id int PRIMARY KEY,\n\
         shape geography NOT NULL\n\
         size int,\n\
         area AS (w * h),\n\
         b_id int REFERENCES b (id),\n\
         parent_id int REFERENCES a (id),\n\
         c_id varchar(9) REFERENCES c,\n\
         FOREIGN KEY (id, size) REFERENCES c (id, n),\n\
         id text\n\
         );\n\
         CREATE TABLE c (id int PRIMARY KEY, n int);\n\
         CREATE TABLE d AS SELECT * FROM a;\n\
         CREATE TABLE c (id int);\n\
         this is not sql;\n\
         CREATE TABLE e (x int;\n",
    );
    assert_eq!(
        said(&r),
        [
            "3: charted doesn't know the type \"geography\", so \"shape\" is read as text. Change it if that's wrong.",
            "4: A comma seems to be missing before \"size\"; it was read as a column of its own.",
            "5: \"area\" has no type here, so it was taken from its name: text.",
            "6: \"a.b_id\" refers to the table \"b\", which isn't here; there is no relationship for it.",
            "7: \"a.parent_id\" refers to its own table, which a relationship can't do; it was left out.",
            "8: \"a.c_id\" is text and \"c.id\" is a whole number. Give them the same type to relate them.",
            "9: The key of a.id, size has several columns, and a relationship has one; it was left out.",
            "10: \"a\" has two columns called \"id\"; the second was left out.",
            "13: The table \"d\" gets its columns from somewhere else, so it was left out. List its columns instead.",
            "14: The table \"c\" is here twice; the second one was left out.",
            "15: charted can't read \"this is not sql\" here; it was left out.",
            "16: The bracket opened here is never closed.",
        ]
    );
    assert!(
        r.schema.table("e").is_some(),
        "what could be read of it stays"
    );
    assert_eq!(r.schema.table("a").unwrap().columns.len(), 7);
}

#[test]
fn an_open_quote_stops_the_reading_and_says_so() {
    let r = read(
        "CREATE TABLE a (id int);\nCREATE TABLE b (n text DEFAULT 'oops);\nCREATE TABLE c (id int);",
    );
    let s = said(&r);
    assert!(
        s.contains(
            &"2: This text or comment is never closed, so what follows it wasn't read.".to_string()
        ),
        "{s:?}"
    );
    assert_eq!(r.schema.tables[0].name, "a");
}

#[test]
fn the_same_table_in_two_schemas_keeps_both() {
    let s = clean(
        "CREATE TABLE new.orders (id int PRIMARY KEY); CREATE TABLE old.orders (id int, new_id int REFERENCES new.orders(id));",
    );
    assert_eq!(s.tables[1].name, "old.orders");
    assert_eq!(s.tables[1].source_name.as_deref(), Some("orders"));
    assert_eq!(links(&s), ["old.orders.new_id -> orders.id"]);
}

#[test]
fn columns_come_from_alter_table_too() {
    let s = clean(
        "CREATE TABLE a (id int);\nALTER TABLE a ADD COLUMN name varchar(20), ADD COLUMN born date;\n\
         ALTER TABLE a ADD PRIMARY KEY (id);\nALTER TABLE a ADD (x int, y decimal(9,2));",
    );
    assert_eq!(s.tables[0].columns.len(), 5);
    assert_eq!(s.tables[0].key, ["id"]);
}

#[test]
fn reads_plain_lists_of_every_shape() {
    let same = |text: &str| {
        let s = read(text).schema;
        s.check().unwrap();
        let shape: Vec<(String, Vec<String>)> = (s.tables.iter())
            .map(|t| {
                (
                    t.name.clone(),
                    t.columns
                        .iter()
                        .map(|c| format!("{} {:?}", c.name, c.data_type))
                        .collect(),
                )
            })
            .collect();
        assert_eq!(
            shape,
            [
                (
                    "Sales".to_string(),
                    vec![
                        "SaleID Int64".to_string(),
                        "CustomerID Int64".into(),
                        "SaleDate Date".into(),
                        "Amount Decimal".into()
                    ]
                ),
                (
                    "Customer".to_string(),
                    vec!["CustomerID Int64".to_string(), "City String".into()]
                ),
            ],
            "{text}"
        );
        assert_eq!(
            links(&s)
                .iter()
                .map(|l| l.replace(" ?", ""))
                .collect::<Vec<_>>(),
            ["Sales.CustomerID -> Customer.CustomerID"],
            "{text}"
        );
        assert_eq!(s.tables[0].key, ["SaleID"], "{text}");
    };
    same("Sales: SaleID, CustomerID, SaleDate, Amount decimal(9,2)\nCustomer: CustomerID, City");
    same(
        "Sales(SaleID int, CustomerID, SaleDate date, Amount decimal(9,2))\nCustomer (CustomerID, City)",
    );
    same(
        "Sales\n  SaleID int PK\n  CustomerID int FK\n  SaleDate\n  Amount money\n\nCustomer\n  CustomerID PK\n  City text",
    );
    same("Sales\nSaleID\nCustomerID\nSaleDate\nAmount: money\n\nCustomer\nCustomerID\nCity");
    same(
        "## Sales\n- SaleID\n- CustomerID -> Customer\n- SaleDate (date)\n- Amount (currency)\n## Customer\n- CustomerID\n- City",
    );
    same(
        "Sales (\n SaleID int,\n CustomerID int,\n SaleDate date,\n Amount decimal(9,2)\n)\nCustomer (\n CustomerID int,\n City varchar(20))",
    );
    same(
        "TABLE_NAME,COLUMN_NAME,DATA_TYPE\nSales,SaleID,int\nSales,CustomerID,int\nSales,SaleDate,date\nSales,Amount,money\nCustomer,CustomerID,int\nCustomer,City,nvarchar",
    );
    same(
        "dbo\tSales\tSaleID\tint\ndbo\tSales\tCustomerID\tint\ndbo\tSales\tSaleDate\tdate\ndbo\tSales\tAmount\tmoney\ndbo\tCustomer\tCustomerID\tint\ndbo\tCustomer\tCity\ttext",
    );
    same(
        "dbo.Sales.SaleID int\ndbo.Sales.CustomerID int\ndbo.Sales.SaleDate\ndbo.Sales.Amount money\ndbo.Customer.CustomerID\ndbo.Customer.City",
    );
    same(
        "Sales[SaleID]\nSales[CustomerID]\nSales[SaleDate]\nSales[Amount] money\nCustomer[CustomerID]\nCustomer[City]",
    );
    same(
        "Sales: SaleID, CustomerID, SaleDate, Amount money\nCustomer: CustomerID, City\nSales.CustomerID -> Customer.CustomerID",
    );
}

#[test]
fn guesses_are_marked_and_told() {
    let r = read("Sales: OrderID, ProductID, Order Date, Amount\nProduct: ProductID, Name");
    assert_eq!(
        said(&r),
        [
            "The keys were taken from the columns' names.",
            "Relationships suggested by the columns' names: 1. Check them before you go on.",
            "1: Read \"Order Date\" as the column \"Order\" with the type Date. Put the name in quotes if that's wrong.",
        ]
    );
    assert_eq!(links(&r.schema), ["Sales.ProductID -> Product.ProductID ?"]);
    assert!(r.schema.tables[0].column("Amount").unwrap().guessed);
    assert!(!r.schema.tables[0].column("Order").unwrap().guessed);
    let quoted = read("Sales: OrderID, \"Order Date\"\nProduct: ProductID, Name");
    assert_eq!(quoted.schema.tables[0].columns[1].name, "Order Date");
    assert_eq!(quoted.schema.tables[0].columns[1].data_type, Date);
}

#[test]
fn suggests_relationships_by_names_alone_only_when_none_are_given() {
    let s = read(
        "dim_date: date_key int, date\nCustomers: id, name\nProducts: id, category_id\nCategories: id, name\n\
         fact_sales: customer_id, product_id, order_date_key, ship_date_key, amount",
    )
    .schema;
    assert_eq!(
        links(&s),
        [
            "Products.category_id -> Categories.id ?",
            "fact_sales.customer_id -> Customers.id ?",
            "fact_sales.product_id -> Products.id ?",
            "fact_sales.order_date_key -> dim_date.date_key ?",
            "fact_sales.ship_date_key -> dim_date.date_key ?",
        ]
    );
    let some = read("CREATE TABLE a (id int PRIMARY KEY); CREATE TABLE b (id int PRIMARY KEY, a_id int REFERENCES a, c_id int); CREATE TABLE c (id int PRIMARY KEY)").schema;
    assert_eq!(links(&some), ["b.a_id -> a.id"]);
}

#[test]
fn odd_input_never_panics_and_stays_bounded() {
    for t in [
        "",
        "   \n\n",
        "(((((",
        "CREATE TABLE",
        "CREATE TABLE (",
        "CREATE TABLE t",
        "CREATE TABLE t (",
        "CREATE TABLE t ()",
        "create table a.b.c.d.e (x int)",
        "ALTER TABLE",
        "ALTER TABLE x ADD",
        "CREATE TABLE t (, ,);;;",
        "'",
        "[",
        "/*",
        "$$",
        "$x",
        "a:",
        ":",
        "::",
        "->",
        "a -> b",
        "a.b -> c.d",
        "x(",
        "x)",
        ")",
        ",",
        "é: ü, ß date",
        "İ references x",
        "Table\t\t\n\t\t",
        "table,column\n,\n",
        "CREATE TABLE t (a int REFERENCES)",
        "CREATE TABLE t (a)",
        "CREATE TABLE t (CONSTRAINT)",
        "CREATE TABLE t (PRIMARY KEY)",
        "CREATE TABLE t (a int DEFAULT",
        "\"",
        "\"a",
        "\"\"",
        "[]: []",
    ] {
        let r = read(t);
        assert!(
            r.schema.tables.is_empty() || r.schema.check().is_ok(),
            "{t:?}: {:?}",
            r.schema.check()
        );
        assert!(
            !r.schema.tables.is_empty() || r.messages.iter().any(|m| m.problem),
            "{t:?} says nothing"
        );
    }
    // Every way to cut a real schema short.
    for (i, _) in POSTGRES.char_indices() {
        let r = read(&POSTGRES[..i]);
        assert!(r.schema.tables.is_empty() || r.schema.check().is_ok());
    }
    let many: String = (0..500)
        .map(|i| format!("CREATE TABLE t{i} (id int PRIMARY KEY);\n"))
        .collect();
    let r = read(&many);
    assert_eq!(r.schema.tables.len(), MAX_TABLES);
    assert!(said(&r).iter().any(|m| m.contains("up to 200 tables")));
    let wide = format!(
        "CREATE TABLE t ({})",
        (0..60_000)
            .map(|i| format!("c{i} odd"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let r = read(&wide);
    assert_eq!(r.schema.tables[0].columns.len(), MAX_COLUMNS);
    let wide = format!(
        "CREATE TABLE t ({})",
        (0..60_000)
            .map(|i| format!("c{i} odd"))
            .collect::<Vec<_>>()
            .join(",")
    );
    let r = read(&wide);
    assert_eq!(r.schema.tables[0].columns.len(), MAX_COLUMNS);
    assert!(r.messages.len() <= MAX_MESSAGES + 1);
    assert!(read(&"x".repeat(MAX_TEXT + 1)).messages[0].problem);
}

// Rows.

const STAR: &str = "
CREATE TABLE dbo.DimDate (DateKey int PRIMARY KEY, [Date] date, [Year] int, MonthName varchar(20), MonthNumber int, IsWeekend bit);
CREATE TABLE dbo.DimCustomer (CustomerKey int PRIMARY KEY, CustomerName varchar(60), City varchar(40), Country varchar(40), Segment varchar(20));
CREATE TABLE dbo.DimProduct (ProductCode char(3) PRIMARY KEY, ProductName varchar(60), CategoryId int REFERENCES dbo.Category);
CREATE TABLE dbo.Category (CategoryId int PRIMARY KEY, Name varchar(30));
CREATE TABLE dbo.Orders (OrderId uniqueidentifier PRIMARY KEY, CustomerKey int REFERENCES dbo.DimCustomer, OrderDateKey int REFERENCES dbo.DimDate, ShipDateKey int REFERENCES dbo.DimDate, Status varchar(10) CHECK (Status IN ('Paid','Open')));
CREATE TABLE dbo.OrderLines (OrderId uniqueidentifier REFERENCES dbo.Orders, LineNumber int, ProductCode char(3) REFERENCES dbo.DimProduct, Quantity int, UnitPrice money, Discount decimal(4,2), LineTotal money, PRIMARY KEY (OrderId, LineNumber));
CREATE TABLE dbo.CustomerDetails (CustomerKey int PRIMARY KEY REFERENCES dbo.DimCustomer, Email varchar(80), Phone varchar(20));
CREATE TABLE dbo.ProductTags (ProductCode char(3) REFERENCES dbo.DimProduct, Tag varchar(10), PRIMARY KEY (ProductCode, Tag));
";

fn column<'a>(s: &Schema, rows: &'a [Rows], table: &str, column: &str) -> &'a [Cell] {
    let t = s.tables.iter().position(|t| t.name == table).unwrap();
    let c = s.tables[t]
        .columns
        .iter()
        .position(|c| c.name == column)
        .unwrap();
    &rows[t].columns[c]
}

fn text(c: &Cell) -> String {
    format!("{c:?}")
}

fn holds_together(s: &Schema, rows: &[Rows]) {
    for (t, r) in s.tables.iter().zip(rows) {
        assert!(r.count > 0, "{} has no rows", t.name);
        for (c, cells) in t.columns.iter().zip(&r.columns) {
            assert_eq!(cells.len(), r.count, "{}.{}", t.name, c.name);
            for cell in cells {
                let fits = match cell {
                    Cell::Null => !c.required || c.data_type == Binary,
                    Cell::Int(_) => c.data_type == Int64,
                    Cell::Num(n) => matches!(c.data_type, Double | Decimal) && n.is_finite(),
                    Cell::Bool(_) => c.data_type == Boolean,
                    Cell::Text(x) => {
                        c.data_type == TEXT
                            && crate::sqltypes::text_size(&c.sql_type)
                                .is_none_or(|n| x.chars().count() <= n)
                    }
                    Cell::Day(_) => c.data_type == Date,
                    Cell::Moment(_) => matches!(c.data_type, DateTime | DateTimeTz),
                    Cell::Clock(_) => c.data_type == Time,
                };
                assert!(fits, "{}.{} holds {cell:?}", t.name, c.name);
            }
        }
        if !t.key.is_empty() {
            let mut keys = HashSet::new();
            for i in 0..r.count {
                let key: Vec<_> = (t.key.iter())
                    .map(|k| text(&column(s, rows, &t.name, k)[i]))
                    .collect();
                assert!(keys.insert(key), "{} repeats a key", t.name);
            }
        }
    }
    for l in &s.relationships {
        let to: HashSet<_> = column(s, rows, &l.to_table, &l.to_column)
            .iter()
            .map(text)
            .collect();
        assert_eq!(
            to.len(),
            column(s, rows, &l.to_table, &l.to_column).len(),
            "{l:?} repeats"
        );
        for v in column(s, rows, &l.from_table, &l.from_column) {
            // A date that something isn't done by yet; the types above say where it may be.
            if *v == Cell::Null {
                continue;
            }
            assert!(to.contains(&text(v)), "{l:?}: {v:?} has no row");
        }
    }
}

#[test]
fn rows_fit_the_types_keys_and_relationships() {
    let s = clean(STAR);
    let rows = make(&s, 1, TODAY);
    holds_together(&s, &rows);
    let count: HashMap<&str, usize> = s
        .tables
        .iter()
        .zip(&rows)
        .map(|(t, r)| (t.name.as_str(), r.count))
        .collect();
    // Whole years of days; facts have the most rows.
    assert_eq!(count["DimDate"], 365 + 366 + 365);
    assert!(count["OrderLines"] > count["DimDate"] && count["OrderLines"] > count["Orders"]);
    assert!(count["Orders"] > count["DimCustomer"] && count["Category"] < 12);
    // Values agree with each other and with what their columns are called.
    assert_eq!(
        column(&s, &rows, "DimDate", "DateKey")[0],
        Cell::Int(20240101)
    );
    assert_eq!(
        column(&s, &rows, "DimDate", "MonthName")[31],
        Cell::Text("February".into())
    );
    for v in column(&s, &rows, "Orders", "Status") {
        assert!(["Text(\"Paid\")", "Text(\"Open\")"].contains(&text(v).as_str()));
    }
    let (q, p) = (
        column(&s, &rows, "OrderLines", "Quantity"),
        column(&s, &rows, "OrderLines", "UnitPrice"),
    );
    let (d, total) = (
        column(&s, &rows, "OrderLines", "Discount"),
        column(&s, &rows, "OrderLines", "LineTotal"),
    );
    for i in 0..count["OrderLines"] {
        let (Cell::Int(q), Cell::Num(p), Cell::Num(d), Cell::Num(t)) =
            (&q[i], &p[i], &d[i], &total[i])
        else {
            panic!()
        };
        assert!(
            (*q as f64 * p * (1.0 - d) - t).abs() < 0.011,
            "{q} × {p} − {d} isn't {t}"
        );
    }
    let shipped = column(&s, &rows, "Orders", "ShipDateKey");
    for (o, s) in column(&s, &rows, "Orders", "OrderDateKey")
        .iter()
        .zip(shipped)
    {
        let (Cell::Int(o), Cell::Int(s)) = (o, s) else {
            panic!()
        };
        assert!(o <= s && *s <= 20261231 && *o <= 20261225);
    }
    for (city, country) in column(&s, &rows, "DimCustomer", "City").iter().zip(column(
        &s,
        &rows,
        "DimCustomer",
        "Country",
    )) {
        assert!(
            charted_samplegen::names::CITIES
                .iter()
                .any(|c| text(&Cell::Text(c.0.into())) == text(city)
                    && text(&Cell::Text(c.1.into())) == text(country))
        );
    }
}

#[test]
fn rows_are_the_same_for_the_same_seed() {
    let s = clean(STAR);
    assert_eq!(make(&s, 7, TODAY), make(&s, 7, TODAY));
    assert_ne!(make(&s, 7, TODAY), make(&s, 8, TODAY));
}

#[test]
fn rows_for_awkward_schemas_hold_together() {
    for sql in [
        // A circle, and keys that are foreign keys of each other.
        "CREATE TABLE a (id int PRIMARY KEY, b_id int REFERENCES b); CREATE TABLE b (id int PRIMARY KEY, c_id int REFERENCES c); CREATE TABLE c (id int PRIMARY KEY, a_id int REFERENCES a);",
        "CREATE TABLE d (id int PRIMARY KEY REFERENCES c); CREATE TABLE c (id int PRIMARY KEY REFERENCES b); CREATE TABLE b (id int PRIMARY KEY);",
        // Small keys.
        "CREATE TABLE flag (f bit PRIMARY KEY); CREATE TABLE x (f bit REFERENCES flag, code char(1) PRIMARY KEY, n decimal(3,2), s tinyint);",
        "CREATE TABLE only (a int, b int, PRIMARY KEY (a, b));",
        "CREATE TABLE t (d date PRIMARY KEY, m timestamp UNIQUE, z time, b bytea NOT NULL, tz timestamptz, s varchar(2) UNIQUE);",
        "CREATE TABLE l (k enum('a','b','c') PRIMARY KEY); CREATE TABLE m (k enum('a','b','c') REFERENCES l, j int, PRIMARY KEY (k, j));",
    ] {
        let s = clean(sql);
        holds_together(&s, &make(&s, 3, TODAY));
    }
}

#[test]
fn a_large_schema_gets_fewer_rows() {
    let sql: String = (0..200)
        .map(|i| {
            let columns: Vec<_> = (0..40)
                .map(|c| format!("c{c}_amount decimal(9,2)"))
                .collect();
            format!(
                "CREATE TABLE t{i} (id int PRIMARY KEY, on_date date, {});\n",
                columns.join(", ")
            )
        })
        .collect();
    let s = clean(&sql);
    let rows = make(&s, 1, TODAY);
    let cells: usize = rows.iter().map(|r| r.count * r.columns.len()).sum();
    assert!(cells < 400_000, "{cells}");
    holds_together(&s, &rows);
}

#[test]
fn the_window_knows_every_message() {
    let ts = include_str!("../../../ui/src/schema/messages.ts");
    for m in MESSAGES {
        let written = format!("msg(\"{}\")", m.replace('"', "\\\""));
        assert!(
            ts.contains(&written),
            "ui/src/schema/messages.ts has no {m:?}"
        );
    }
}

#[test]
fn a_key_of_any_size_gets_its_rows() {
    // varchar(0) once looked for a second empty text that differs from the first, forever.
    for size in 0..=9 {
        for name in ["code", "name", "email", "label"] {
            let r = read(&format!(
                "CREATE TABLE a (x int, {name} varchar({size}) PRIMARY KEY); \
                 CREATE TABLE b (id int, a_id varchar({size}) REFERENCES a ({name}));"
            ));
            let rows = rows::make(&r.schema, 24, 20_000);
            let keys: std::collections::HashSet<String> = rows[0].columns[1]
                .iter()
                .map(|c| format!("{c:?}"))
                .collect();
            assert!(rows[0].count > 0, "{name} {size}");
            assert_eq!(keys.len(), rows[0].count, "{name} {size}");
        }
    }
}

#[test]
fn text_after_the_bracket_that_closes_a_table_is_passed_over() {
    let r = read("Sales (\n  Amount decimal(10,2),\n  Total int) é\n\nStore\n  City text\n");
    let names: Vec<_> = (r.schema.tables.iter())
        .map(|t| (t.name.as_str(), t.columns.len()))
        .collect();
    assert_eq!(names, [("Sales", 2), ("Store", 1)]);
}

#[test]
fn values_that_a_column_can_have_are_short_and_told_apart() {
    let long = "x".repeat(300_000);
    let r = read(&format!(
        "CREATE TABLE a (s varchar(20) CHECK (s IN ('{long}', 'new', 'old', 'new')), e enum('{long}', 'a', 'a'));"
    ));
    let values: Vec<_> = r.schema.tables[0]
        .columns
        .iter()
        .map(|c| c.values.clone())
        .collect();
    assert_eq!(values, [vec!["new", "old"], vec!["a"]]);
}

#[test]
fn a_check_on_a_number_says_how_large_it_is() {
    let r = read(
        "CREATE TABLE a (
            b decimal(9,2) CHECK (b BETWEEN 2.5 AND 9), c int CHECK ((c >= 1) AND (c <= 7)),
            d int CHECK (d BETWEEN -5 AND 5), e int CHECK (e > 0), f int CHECK (f < b AND f > 1),
            g text CHECK (g BETWEEN 1 AND 2), h int CHECK (h BETWEEN 1 AND 2 OR h > 50),
            i int CHECK (i BETWEEN 9 AND 2), j int CHECK (j NOT BETWEEN 1 AND 2));",
    );
    let ranges: Vec<_> = (r.schema.tables[0].columns.iter())
        .map(|c| c.range)
        .collect();
    let none = [None; 6];
    let some = [Some((2.5, 9.0)), Some((1.0, 7.0)), Some((-5.0, 5.0))];
    assert_eq!(ranges, [&some[..], &none[..]].concat());
}

#[test]
fn rows_have_the_sizes_a_schema_gives() {
    let s = clean(
        "CREATE TABLE item (item varchar(20) PRIMARY KEY CHECK (item IN ('Tea', 'Soup', 'Roast')),
            price decimal(9,2) CHECK (price BETWEEN 3 AND 12));
         CREATE TABLE sale (id int PRIMARY KEY, day date, item varchar(20) REFERENCES item (item),
            quantity int, amount decimal(9,2));
         CREATE TABLE job (id int PRIMARY KEY, day date, cost decimal(9,2),
            amount decimal(9,2) CHECK (amount BETWEEN 50 AND 900),
            guests int CHECK (guests BETWEEN 1 AND 6),
            stock int CHECK (stock BETWEEN 0 AND 1000000));",
    );
    let rows = rows::make(&s, 24, 20_000);
    holds_together(&s, &rows);
    let numbers = |table: &str, name: &str| -> Vec<f64> {
        (column(&s, &rows, table, name).iter())
            .map(|c| match c {
                Cell::Int(n) => *n as f64,
                Cell::Num(n) => *n,
                other => panic!("{other:?}"),
            })
            .collect()
    };
    // The cheapest first, as they are listed.
    assert_eq!(numbers("item", "price"), [3.0, 6.0, 12.0]);
    let (many, amounts) = (numbers("sale", "quantity"), numbers("sale", "amount"));
    for (n, amount) in many.iter().zip(&amounts) {
        assert!(*amount <= 12.0 * n && *amount >= 3.0 * n * 0.75 - 0.01);
    }
    let (amounts, costs) = (numbers("job", "amount"), numbers("job", "cost"));
    for (amount, cost) in amounts.iter().zip(&costs) {
        assert!(
            (50.0..=900.0).contains(amount) && cost < amount,
            "{amount} {cost}"
        );
    }
    let small = amounts.iter().filter(|a| **a < 300.0).count();
    assert!(small * 2 > amounts.len(), "more small ones than large ones");
    let guests: HashSet<i64> = numbers("job", "guests").iter().map(|n| *n as i64).collect();
    assert_eq!(guests, (1..=6).collect());
    // A check that only keeps mistakes out says nothing of what is usual.
    assert!(numbers("job", "stock").iter().all(|n| *n <= 480.0));
}

// Numbers that are compared.

/// Their sum by a text or key of the same row, or all of them under "".
fn sums(s: &Schema, rows: &[Rows], table: &str, number: &str, by: &str) -> HashMap<String, f64> {
    let mut out = HashMap::new();
    let numbers = column(s, rows, table, number);
    for (i, n) in numbers.iter().enumerate() {
        let n = match n {
            Cell::Int(n) => *n as f64,
            Cell::Num(n) => *n,
            other => panic!("{table}.{number} holds {other:?}"),
        };
        let key = if by.is_empty() {
            String::new()
        } else {
            text(&column(s, rows, table, by)[i])
        };
        *out.entry(key).or_insert(0.0) += n;
    }
    out
}

/// A plan is compared with what was done, in all and by group.
fn agrees(s: &Schema, rows: &[Rows], actual: (&str, &str), plan: (&str, &str), by: &str) {
    let all = |x: (&str, &str)| sums(s, rows, x.0, x.1, "")[""];
    let off = all(actual) / all(plan) - 1.0;
    assert!(off.abs() < 0.1, "{actual:?} is {off} off {plan:?}");
    let (a, p) = (
        sums(s, rows, actual.0, actual.1, by),
        sums(s, rows, plan.0, plan.1, by),
    );
    let mut offs = Vec::new();
    for (k, a) in &a {
        let off = a / p[k] - 1.0;
        assert!(off.abs() < 0.3, "{actual:?} of {k} is {off} off {plan:?}");
        offs.push(off);
    }
    assert!(
        offs.iter().any(|o| *o > 0.0) && offs.iter().any(|o| *o < 0.0),
        "all of {plan:?} go one way: {offs:?}"
    );
}

/// The ends of months, a short February and the turn of the year.
fn days() -> impl Iterator<Item = i64> {
    (0..12).map(|m| TODAY - 360 + 31 * m)
}

#[test]
fn a_plan_in_a_table_of_its_own_is_near_what_it_is_for() {
    // By month and what both refer to; as whole numbers, with keys, and under other names.
    for (sql, actual, plan, by) in [
        (
            "CREATE TABLE rep (id int PRIMARY KEY, name varchar(40)); \
             CREATE TABLE sales (id int PRIMARY KEY, rep_id int REFERENCES rep, sold_on date, amount decimal(12,2)); \
             CREATE TABLE sales_target (id int PRIMARY KEY, rep_id int REFERENCES rep, month date, target_amount int);",
            ("sales", "amount"),
            ("sales_target", "target_amount"),
            "rep_id",
        ),
        // The actual rows get there through the order and the product.
        (
            "CREATE TABLE category (id int PRIMARY KEY, name varchar(40)); \
             CREATE TABLE product (id int PRIMARY KEY, name varchar(40), category_id int REFERENCES category); \
             CREATE TABLE customer (id int PRIMARY KEY, name varchar(40)); \
             CREATE TABLE orders (id int PRIMARY KEY, customer_id int REFERENCES customer, order_date date); \
             CREATE TABLE order_line (order_id int REFERENCES orders, line int, product_id int REFERENCES product, quantity int, line_total decimal(12,2), PRIMARY KEY (order_id, line)); \
             CREATE TABLE forecast (category_id int REFERENCES category, month date, amount decimal(12,2), PRIMARY KEY (category_id, month));",
            ("order_line", "line_total"),
            ("forecast", "amount"),
            "category_id",
        ),
        // No relationships at all: the same column in both.
        (
            "CREATE TABLE expenses (spent_on date, department varchar(40), amount decimal(12,2)); \
             CREATE TABLE budget (year int, department varchar(40), amount decimal(12,2));",
            ("expenses", "amount"),
            ("budget", "amount"),
            "department",
        ),
    ] {
        let s = clean(sql);
        assert!(days().any(|d| civil(last_day(d)).1 == 11));
        for today in days() {
            let rows = make(&s, 24, today);
            holds_together(&s, &rows);
            // Plans go to the end of the year, so whole years are compared: the last month
            // there are rows for is November.
            if civil(last_day(today)).1 != 11 {
                continue;
            }
            let there = s.table(actual.0).unwrap().column(by).is_some();
            let by = if there { by } else { "" };
            if by.is_empty() {
                let all = |x: (&str, &str)| sums(&s, &rows, x.0, x.1, "")[""];
                let off = all(actual) / all(plan) - 1.0;
                assert!(off.abs() < 0.12, "{off}");
            } else {
                agrees(&s, &rows, actual, plan, by);
            }
        }
    }
}

#[test]
fn a_plan_beside_the_actual_number_or_on_what_it_refers_to_is_near_it() {
    let s = clean(
        "CREATE TABLE rep (id int PRIMARY KEY, name varchar(40), annual_quota decimal(12,2)); \
         CREATE TABLE project (id int PRIMARY KEY, name varchar(40), budget decimal(12,2)); \
         CREATE TABLE work (id int PRIMARY KEY, rep_id int REFERENCES rep, project_id int REFERENCES project, done_on date, amount decimal(12,2)); \
         CREATE TABLE monthly (month date, region varchar(20), revenue decimal(12,2), budget decimal(12,2), cost decimal(12,2), revenue_last_year decimal(12,2), planned_cost int, planned_hours int, actual_hours int, gross_margin decimal(12,2));",
    );
    for today in days() {
        let rows = make(&s, 24, today);
        holds_together(&s, &rows);
        agrees(
            &s,
            &rows,
            ("monthly", "revenue"),
            ("monthly", "budget"),
            "region",
        );
        agrees(
            &s,
            &rows,
            ("monthly", "cost"),
            ("monthly", "planned_cost"),
            "region",
        );
        let all = |t: &str, c: &str| sums(&s, &rows, t, c, "")[""];
        let hours = all("monthly", "actual_hours") / all("monthly", "planned_hours");
        assert!((0.8..1.2).contains(&hours), "{hours}");
        let growth = all("monthly", "revenue") / all("monthly", "revenue_last_year") - 1.0;
        assert!((0.02..0.15).contains(&growth), "{growth}");
        let margin = all("monthly", "gross_margin") / all("monthly", "revenue");
        assert!((0.2..0.6).contains(&margin), "{margin}");
        assert!((all("project", "budget") / all("work", "amount") - 1.0).abs() < 0.1);
        let (y, m, _) = civil(last_day(today));
        let years = 2.0 + f64::from(m) / 12.0;
        let quota = all("rep", "annual_quota") * years / all("work", "amount");
        assert!((quota - 1.0).abs() < 0.1, "{quota} in {y}-{m}");
    }
}

#[test]
fn nothing_sells_for_less_than_it_costs() {
    let s = clean(
        "CREATE TABLE product (id int PRIMARY KEY, name varchar(40), list_price decimal(9,2), unit_cost decimal(9,2)); \
         CREATE TABLE sales (id int PRIMARY KEY, product_id int REFERENCES product, sold_on date, quantity int, unit_price decimal(9,2), unit_cost decimal(9,2), amount decimal(9,2), cost decimal(9,2));",
    );
    let rows = make(&s, 24, TODAY);
    let of = |t: &str, c: &str| -> Vec<f64> {
        (column(&s, &rows, t, c).iter())
            .map(|c| match c {
                Cell::Num(n) => *n,
                Cell::Int(n) => *n as f64,
                other => panic!("{other:?}"),
            })
            .collect()
    };
    let (price, cost) = (of("product", "list_price"), of("product", "unit_cost"));
    assert!(price.iter().zip(&cost).all(|(p, c)| c < p));
    let (sold, amount, total) = (
        of("sales", "product_id"),
        of("sales", "amount"),
        of("sales", "cost"),
    );
    let (each, one) = (of("sales", "unit_price"), of("sales", "unit_cost"));
    let ids = of("product", "id");
    for i in 0..sold.len() {
        assert!(total[i] < amount[i], "{} for {}", total[i], amount[i]);
        // It has the product's price.
        let p = ids.iter().position(|id| *id == sold[i]).unwrap();
        assert_eq!((each[i], one[i]), (price[p], cost[p]));
    }
}

#[test]
fn what_is_not_done_yet_has_no_date_and_the_rows_end_with_a_month() {
    let s = clean(
        "CREATE TABLE ticket (id int PRIMARY KEY, opened date, closed date, status varchar(20), priority varchar(10), reply_hours decimal(6,1), due_hours int);",
    );
    for today in days() {
        let last = last_day(today);
        assert!(last < today && today - last <= 62 && civil(last + 1).2 == 1);
        assert_ne!(civil(last).1, 12, "a month of the year is left");
        let rows = make(&s, 24, today);
        let mut open = 0;
        let mut in_time = 0;
        let of = |c: &str| column(&s, &rows, "ticket", c);
        for i in 0..rows[0].count {
            let Cell::Day(from) = of("opened")[i] else {
                panic!()
            };
            assert!(from <= last);
            let done = match of("closed")[i] {
                Cell::Null => {
                    open += 1;
                    false
                }
                Cell::Day(to) => {
                    assert!(from <= to && to <= last);
                    true
                }
                _ => panic!(),
            };
            assert_eq!(of("status")[i] == Cell::Text("Completed".into()), done);
            let (Cell::Num(took), Cell::Int(due)) = (&of("reply_hours")[i], &of("due_hours")[i])
            else {
                panic!()
            };
            in_time += usize::from(*took <= *due as f64);
        }
        assert!(open > 5 && open < rows[0].count / 20, "{open} open");
        let share = in_time as f64 / rows[0].count as f64;
        assert!((0.8..0.97).contains(&share), "{share} in time");
    }
}

fn texts(cells: &[Cell]) -> HashSet<String> {
    cells
        .iter()
        .filter_map(|c| match c {
            Cell::Text(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_comment_that_lists_values_gives_the_rows_theirs() {
    let s = clean(
        "CREATE TABLE visit (
           visit_id int PRIMARY KEY,
           state_code varchar(9) NOT NULL, -- new, old
           status varchar(20) NOT NULL, -- Attended, Did not attend, Cancelled
           billing varchar(20) COMMENT 'monthly / annual',
           note1 varchar(90) COMMENT 'see the wiki, or ask',
           kind varchar(20) -- the kind of visit, if known
         );",
    );
    let values = |c: &str| s.table("visit").unwrap().column(c).unwrap().values.clone();
    assert_eq!(
        values("status"),
        ["Attended", "Did not attend", "Cancelled"]
    );
    assert_eq!(values("billing"), ["monthly", "annual"]);
    for prose in ["note1", "kind", "state_code"] {
        assert!(values(prose).is_empty(), "{prose}: {:?}", values(prose));
    }
    let rows = make(&s, 24, 20_000);
    assert_eq!(texts(column(&s, &rows, "visit", "status")).len(), 3);
}

#[test]
fn appointments_are_spread_over_every_month_and_booked_before() {
    let s = clean(
        "CREATE TABLE specialty (specialty_id int PRIMARY KEY, specialty_name varchar(80), target_days int);
         CREATE TABLE clinician (clinician_id int PRIMARY KEY, full_name varchar(80), specialty_id int REFERENCES specialty);
         CREATE TABLE appointment (appointment_id int PRIMARY KEY, clinician_id int REFERENCES clinician, booked_on date NOT NULL, appointment_date date NOT NULL);",
    );
    let rows = make(&s, 24, 20_000);
    let of = |c: &str| column(&s, &rows, "appointment", c);
    // The clinicians have no day of their own to give them.
    let mut months = HashSet::new();
    let mut waits = 0;
    for (booked, seen) in of("booked_on").iter().zip(of("appointment_date")) {
        let (Cell::Day(a), Cell::Day(b)) = (booked, seen) else {
            panic!()
        };
        assert!(a <= b);
        waits += b - a;
        months.insert((civil(*b).0, civil(*b).1));
    }
    assert!(months.len() >= 24, "{} months", months.len());
    let mean = waits as f64 / of("booked_on").len() as f64;
    assert!((8.0..50.0).contains(&mean), "{mean} days");
    assert!(rows[0].count <= 24, "{} specialties", rows[0].count);
    for target in column(&s, &rows, "specialty", "target_days") {
        assert!(matches!(target, Cell::Int(7..=90)), "{target:?}");
    }
}

#[test]
fn some_leave_and_say_why_and_some_pay_late() {
    let s = clean(
        "CREATE TABLE account (account_id int PRIMARY KEY, account_name varchar(80));
         CREATE TABLE subscription (subscription_id int PRIMARY KEY, account_id int REFERENCES account, started_on date NOT NULL, cancelled_on date, cancel_reason varchar(80), mrr decimal(9,2));
         CREATE TABLE lease (lease_id int PRIMARY KEY, start_date date NOT NULL, end_date date, monthly_rent decimal(9,2));
         CREATE TABLE rent_payment (payment_id int PRIMARY KEY, lease_id int REFERENCES lease, due_date date, amount_due decimal(9,2), amount_paid decimal(9,2));
         CREATE TABLE trm_ref (trm_cd int PRIMARY KEY, trm_desc varchar(30));
         CREATE TABLE enrl_fct (enrl_sk int PRIMARY KEY, enrl_dt date, wdrw_dt date, pass_flg char(1), fee_amt decimal(9,2));",
    );
    let rows = make(&s, 24, 20_000);
    let of = |t: &str, c: &str| column(&s, &rows, t, c).to_vec();
    let left = of("subscription", "cancelled_on");
    let why = of("subscription", "cancel_reason");
    for ((from, to), why) in of("subscription", "started_on").iter().zip(&left).zip(&why) {
        assert_eq!(*to == Cell::Null, *why == Cell::Null);
        if let (Cell::Day(from), Cell::Day(to)) = (from, to) {
            assert!(from < to);
        }
    }
    assert!(!texts(&why).contains("Damaged"));
    let share = |c: &[Cell]| c.iter().filter(|c| **c != Cell::Null).count() as f64 / c.len() as f64;
    assert!((0.15..0.5).contains(&share(&left)), "{}", share(&left));
    let withdrew = share(&of("enrl_fct", "wdrw_dt"));
    assert!((0.15..0.5).contains(&withdrew), "{withdrew}");
    assert_eq!(
        texts(&of("enrl_fct", "pass_flg")),
        HashSet::from(["Y".into(), "N".into()])
    );
    let terms = texts(&of("trm_ref", "trm_desc"));
    assert!(terms.contains("Term 1"), "{terms:?}");
    // A lease runs for months.
    for (from, to) in of("lease", "start_date")
        .iter()
        .zip(&of("lease", "end_date"))
    {
        let (Cell::Day(from), Cell::Day(to)) = (from, to) else {
            panic!()
        };
        assert!(to - from >= 180);
    }
    let (mut due, mut paid) = (0.0, 0.0);
    for (d, p) in of("rent_payment", "amount_due")
        .iter()
        .zip(&of("rent_payment", "amount_paid"))
    {
        let (Cell::Num(d), Cell::Num(p)) = (d, p) else {
            panic!()
        };
        assert!(p <= d);
        due += d;
        paid += p;
    }
    assert!((0.8..0.97).contains(&(paid / due)), "{}", paid / due);
}

#[test]
fn a_factory_scraps_little_and_stops_for_its_own_reasons() {
    let s = clean(
        "Lines: LineNo int PK, Line name text, Target per hour int
Stop reasons: Reason code text PK, Reason text
Production log: Date date, LineNo int -> Lines.LineNo, Good pieces int, Scrap pieces int, Run minutes int
Stops: Stop no int PK, Date date, LineNo int -> Lines.LineNo, Reason code text -> Stop reasons.Reason code, Minutes stopped int",
    );
    let rows = make(&s, 24, 20_000);
    let sum = |c: &str| -> i64 {
        (column(&s, &rows, "Production log", c).iter())
            .map(|c| if let Cell::Int(n) = c { *n } else { 0 })
            .sum()
    };
    assert!(sum("Scrap pieces") * 10 < sum("Good pieces"));
    let reasons = texts(column(&s, &rows, "Stop reasons", "Reason"));
    assert!(
        reasons.contains("Breakdown") && !reasons.contains("Changed mind"),
        "{reasons:?}"
    );
    assert!(rows[0].count <= 24, "{} lines", rows[0].count);
}
