//! Makes `.pbix` files in code: a metadata database, a backup around it, XPress9 over
//! that and a zip over it all. Nothing here comes from a real file.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};

pub const STORAGE: &str = "STREAM_STORAGE_SIGNATURE_)!@#$%^&*(";
pub const SINGLE: &str = "This backup was created using XPress9 compression.";
/// The folder the made-up author's computer kept the model in.
pub const HOME: &str = r"\\?\C:\Users\SomeAuthor\Workspace\Data\model.1.db";

pub fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// A zip with these parts.
pub fn zip_of(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        let method = if *name == "DataModel" {
            zip::CompressionMethod::Stored
        } else {
            zip::CompressionMethod::Deflated
        };
        let options = zip::write::SimpleFileOptions::default().compression_method(method);
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The tables of the metadata database this crate reads, with a small shop in them.
pub const SCHEMA: &str = r#"
CREATE TABLE [Model] ([ID] INTEGER PRIMARY KEY, [Name] TEXT, [Culture] TEXT, [Description] TEXT);
CREATE TABLE [DataSource] ([ID] INTEGER PRIMARY KEY, [ConnectionString] TEXT, [Password] TEXT);
CREATE TABLE [Table] ([ID] INTEGER PRIMARY KEY, [Name] TEXT, [Description] TEXT, [DataCategory] TEXT, [LineageTag] TEXT, [IsHidden] INTEGER, [IsPrivate] INTEGER, [SystemFlags] INTEGER);
CREATE TABLE [Column] ([ID] INTEGER PRIMARY KEY, [TableID] INTEGER, [ExplicitName] TEXT, [InferredName] TEXT, [Type] INTEGER, [ExplicitDataType] INTEGER, [InferredDataType] INTEGER, [SourceColumn] TEXT, [Expression] TEXT, [FormatString] TEXT, [LineageTag] TEXT, [IsHidden] INTEGER, [IsKey] INTEGER, [SummarizeBy] INTEGER, [SortByColumnID] INTEGER);
CREATE TABLE [Measure] ([ID] INTEGER PRIMARY KEY, [TableID] INTEGER, [Name] TEXT, [Expression] TEXT, [FormatString] TEXT, [IsHidden] INTEGER, [FormatStringDefinitionID] INTEGER, [DataCategory] TEXT);
CREATE TABLE [Partition] ([ID] INTEGER PRIMARY KEY, [TableID] INTEGER, [Name] TEXT, [Type] INTEGER, [Mode] INTEGER, [QueryDefinition] TEXT);
CREATE TABLE [Relationship] ([ID] INTEGER PRIMARY KEY, [Name] TEXT, [IsActive] INTEGER, [CrossFilteringBehavior] INTEGER, [FromTableID] INTEGER, [FromColumnID] INTEGER, [FromCardinality] INTEGER, [ToTableID] INTEGER, [ToColumnID] INTEGER, [ToCardinality] INTEGER);
CREATE TABLE [Hierarchy] ([ID] INTEGER PRIMARY KEY, [TableID] INTEGER, [Name] TEXT);
CREATE TABLE [Level] ([ID] INTEGER PRIMARY KEY, [HierarchyID] INTEGER, [Ordinal] INTEGER, [Name] TEXT, [ColumnID] INTEGER);
CREATE TABLE [Annotation] ([ID] INTEGER PRIMARY KEY, [ObjectID] INTEGER, [ObjectType] INTEGER, [Name] TEXT, [Value] TEXT);
CREATE TABLE [Role] ([ID] INTEGER PRIMARY KEY, [Name] TEXT, [ModelPermission] INTEGER);
CREATE TABLE [TablePermission] ([ID] INTEGER PRIMARY KEY, [RoleID] INTEGER, [TableID] INTEGER, [FilterExpression] TEXT);
CREATE TABLE [Expression] ([ID] INTEGER PRIMARY KEY, [Name] TEXT, [Expression] TEXT);
CREATE TABLE [ColumnStorage] ([ID] INTEGER PRIMARY KEY, [ColumnID] INTEGER, [Name] TEXT, [DictionaryStorageID] INTEGER);

INSERT INTO [Model] VALUES (1, 'Model', 'en-GB', 'A made-up shop');
INSERT INTO [DataSource] VALUES (1, 'Server=example', 'hunter2');
INSERT INTO [Table] VALUES
  (10, 'Sales', 'Every sale', NULL, 't-sales', 0, 0, 0),
  (11, 'Shop', NULL, NULL, 't-shop', 0, 0, 0),
  (12, 'H$Sales$Shop', NULL, NULL, NULL, 1, 1, 1);
INSERT INTO [Column] VALUES
  (100, 10, 'Shop', NULL, 1, 2, 2, 'Shop', NULL, NULL, 'c1', 0, 0, 2, NULL),
  (101, 10, 'Amount', NULL, 1, 1, 8, 'Amount', NULL, '#,0.00', 'c2', 0, 0, 3, NULL),
  (102, 10, 'Double', NULL, 2, 1, 8, NULL, '[Amount] * 2', NULL, 'c3', 0, 0, 3, NULL),
  (103, 11, 'Name', NULL, 1, 2, 2, 'Name', NULL, NULL, 'c4', 0, 1, 2, NULL),
  (104, 11, 'City', NULL, 1, 2, 2, 'City', NULL, NULL, 'c5', 0, 0, 2, 103),
  (105, 11, 'RowNumber-1', NULL, 3, 6, 6, NULL, NULL, NULL, NULL, 1, 1, 2, NULL);
INSERT INTO [Measure] VALUES (200, 10, 'Total', 'SUM ( Sales[Amount] )', '#,0', 0, NULL, 'ImageUrl');
INSERT INTO [Partition] VALUES
  (300, 10, 'Sales', 4, 0, 'let Source = Sql.Database("server", "shop") in Source'),
  (301, 11, 'Shop', 1, 0, NULL);
INSERT INTO [Relationship] VALUES (400, 'r1', 1, 1, 10, 100, 2, 11, 103, 1);
INSERT INTO [Hierarchy] VALUES (500, 11, 'Place');
INSERT INTO [Level] VALUES (501, 500, 0, 'City', 104), (502, 500, 1, 'Name', 103);
INSERT INTO [Annotation] VALUES (600, 10, 3, 'note', 'kept');
INSERT INTO [Role] VALUES (700, 'North', 2);
INSERT INTO [TablePermission] VALUES (701, 700, 11, 'Shop[City] = "Aarhus"');
INSERT INTO [ColumnStorage] VALUES (800, 100, 'Shop (100)', 900);
"#;

/// A SQLite database made by this SQL.
pub fn database(sql: &str) -> Vec<u8> {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(sql).unwrap();
    conn.serialize("main").unwrap().to_vec()
}

/// How a backup is put together, so that tests can bend one thing.
pub struct Shape<'a> {
    pub files: &'a [(&'a str, &'a [u8])],
    pub checksums: bool,
    pub encrypted: bool,
    /// Changes the directory's XML before it goes in.
    pub directory: &'a dyn Fn(String) -> String,
    /// Changes the log's XML before it goes in.
    pub log: &'a dyn Fn(String) -> String,
}

pub fn same(s: String) -> String {
    s
}

impl<'a> Shape<'a> {
    pub fn of(files: &'a [(&'a str, &'a [u8])]) -> Self {
        Self {
            files,
            checksums: false,
            encrypted: false,
            directory: &same,
            log: &same,
        }
    }

    /// The backup, not compressed.
    pub fn build(&self) -> Vec<u8> {
        let mut out = vec![0u8; 4096];
        let mut directory = String::from("<VirtualDirectory>");
        let mut log = format!(
            "<BackupLog><ServerRoot>{HOME}</ServerRoot><FileGroups><FileGroup><Class>1</Class><PersistLocationPath>{HOME}</PersistLocationPath><FileList><BackupFile><Path>{HOME}\\1.CryptKey.bin</Path><StoragePath>KEY</StoragePath><Size>4</Size></BackupFile></FileList></FileGroup><FileGroup><Class>2</Class><PersistLocationPath>{HOME}</PersistLocationPath><FileList>"
        );
        let mut put = |name: &str, bytes: &[u8]| {
            let at = out.len();
            out.extend_from_slice(bytes);
            if self.checksums {
                out.extend_from_slice(&[1, 2, 3, 4]);
            }
            let size = out.len() - at;
            directory.push_str(&format!(
                "<BackupFile><Path>{name}</Path><Size>{size}</Size><m_cbOffsetHeader>{at}</m_cbOffsetHeader><Delete>false</Delete></BackupFile>"
            ));
        };
        put("KEY", &[9, 9, 9, 9]);
        for (i, (name, bytes)) in self.files.iter().enumerate() {
            put(&format!("S{i}"), bytes);
            log.push_str(&format!(
                "<BackupFile><Path>{HOME}\\{name}</Path><StoragePath>S{i}</StoragePath><Size>{}</Size></BackupFile>",
                bytes.len()
            ));
        }
        log.push_str("</FileList></FileGroup></FileGroups></BackupLog>");
        let mut text = vec![0xff, 0xfe];
        text.extend(wide(&(self.log)(log)));
        put("LOG", &text);
        directory.push_str("</VirtualDirectory>");
        let directory = (self.directory)(directory);
        let at = out.len();
        out.extend_from_slice(directory.as_bytes());
        out.extend_from_slice(&[0; 64]);
        let header = format!(
            "<BackupLog><ErrorCode>{}</ErrorCode><EncryptionFlag>{}</EncryptionFlag><m_cbOffsetHeader>{at}</m_cbOffsetHeader><DataSize>{}</DataSize></BackupLog>",
            self.checksums,
            self.encrypted,
            directory.len()
        );
        let mut head = vec![0xff, 0xfe];
        head.extend(wide(STORAGE));
        assert_eq!(head.len(), 72);
        head.extend(wide(&header));
        out[..head.len()].copy_from_slice(&head);
        out
    }
}

/// A backup in XPress9 chunks of this size.
pub fn packed(backup: &[u8], chunk: usize) -> Vec<u8> {
    let mut out = wide(SINGLE);
    out.resize(102, 0);
    let mut encoder = ripbi_xpress9::Encoder::new().unwrap();
    for raw in backup.chunks(chunk) {
        let small = encoder.encode_chunk(raw).unwrap();
        out.extend((raw.len() as u32).to_le_bytes());
        out.extend((small.len() as u32).to_le_bytes());
        out.extend(small);
    }
    out
}

/// A `DataMashup` part with this section document.
pub fn mashup(m: &str) -> Vec<u8> {
    let package = zip_of(&[("Formulas/Section1.m", m.as_bytes())]);
    let mut out = vec![0; 4];
    out.extend((package.len() as u32).to_le_bytes());
    out.extend(package);
    // Permissions, metadata and the bindings, which are never looked at.
    out.extend([0xff; 40]);
    out
}

pub const LAYOUT: &str = r#"{"config":"{}","sections":[{"name":"p1","displayName":"Overview","width":1280,"height":720,"visualContainers":[{"x":0,"y":0,"z":0,"width":200,"height":100,"config":"{\"name\":\"v1\",\"singleVisual\":{\"visualType\":\"card\",\"projections\":{\"Values\":[{\"queryRef\":\"Sales.Total\"}]},\"prototypeQuery\":{\"From\":[{\"Name\":\"s\",\"Entity\":\"Sales\"}],\"Select\":[{\"Measure\":{\"Expression\":{\"SourceRef\":{\"Source\":\"s\"}},\"Property\":\"Total\"},\"Name\":\"Sales.Total\"}]}}}"}]}]}"#;

pub const M: &str = "section Section1;\n\nshared Shop = let\n    Source = #table(type table [Name = text, City = text], {{\"North\", \"Aarhus\"}})\nin\n    Source;\n\nshared Helper = 1;\n";

/// A whole `.pbix`: the small shop, one column file and a one-page report.
pub fn pbix() -> Vec<u8> {
    let db = database(SCHEMA);
    let column: Vec<u8> = (0..5000u32).flat_map(|i| (i % 251).to_le_bytes()).collect();
    let files: &[(&str, &[u8])] = &[
        ("metadata.sqlitedb", &db),
        (
            r"Sales (10).tbl\1.prt\0.Sales (10).Shop (100).0.idf",
            &column,
        ),
    ];
    pbix_with(&packed(&Shape::of(files).build(), 16 << 10))
}

pub fn pbix_with(model: &[u8]) -> Vec<u8> {
    zip_of(&[
        ("Version", &wide("1.30")),
        ("Report/Layout", &wide(LAYOUT)),
        (
            "Report/StaticResources/RegisteredResources/My%20theme.json",
            br##"{"name":"Mine","dataColors":["#123456"]}"##,
        ),
        ("DataMashup", &mashup(M)),
        ("SecurityBindings", b"\x01\x00\x00\x00never read"),
        ("DataModel", model),
    ])
}

pub fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}
