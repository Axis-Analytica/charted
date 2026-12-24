//! Opens real files from a folder, for a look at more than made-up ones. Not run by
//! default, and nothing from a file is printed but counts:
//! `CHARTED_PBIX_SAMPLES=/folder bin/heavy cargo test -p charted-pbix --test samples -- --ignored --nocapture`

use charted_pbix::{Limits, Report, open};
use std::time::Instant;

#[test]
#[ignore = "needs a folder of .pbix files in CHARTED_PBIX_SAMPLES"]
fn a_folder_of_files() {
    let folder = std::env::var_os("CHARTED_PBIX_SAMPLES").expect("CHARTED_PBIX_SAMPLES");
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "pbix" || e == "pbit"))
        .collect();
    paths.sort();
    let work = tempfile::tempdir().unwrap();
    println!(
        "file | tables | measures | relationships | pages | visuals | bookmarks | theme | filters | report lines | backup files | unpacked MB | seconds"
    );
    for path in &paths {
        let name = path.file_name().unwrap().to_string_lossy();
        let started = Instant::now();
        let p = match open(path, work.path(), &Limits::default()) {
            Ok(p) => p,
            Err(e) => {
                println!("{name} | {e:?}");
                continue;
            }
        };
        let took = started.elapsed().as_secs_f64();
        assert_ne!(p.report, Report::None, "{name}");
        let (mut files, mut bytes) = (0, 0);
        if let Some(d) = &p.data {
            for f in d.backup.files() {
                files += 1;
                bytes += f.size;
                assert!(
                    !f.name.contains(":\\"),
                    "{name}: a file kept its Windows path"
                );
                let end = d
                    .backup
                    .range(&f.name, f.size.saturating_sub(1), f.size.min(1));
                assert!(end.is_ok(), "{name}");
            }
            // What the data step starts from.
            for t in [
                "Column",
                "ColumnStorage",
                "ColumnPartitionStorage",
                "DictionaryStorage",
                "SegmentStorage",
                "StorageFile",
            ] {
                assert!(!d.metadata.rows(t).unwrap().is_empty(), "{name}: {t}");
            }
        }
        let Some(model) = &p.model else {
            println!("{name} | no model");
            continue;
        };
        let i = charted_tmdl::read::from_bim(model, "sample").unwrap();
        let mut skipped = Vec::new();
        let report = match &p.report {
            Report::Layout { layout, files } => {
                charted_tmdl::pbir::read_legacy(&i.model, layout, files, &mut skipped)
            }
            Report::Pbir(files) => charted_tmdl::pbir::read_pbir(&i.model, files, &mut skipped),
            Report::None => unreachable!(),
        }
        .unwrap();
        let visuals: Vec<_> = report.pages.iter().flat_map(|p| &p.visuals).collect();
        let ids: std::collections::HashSet<_> = visuals.iter().map(|v| &v.id).collect();
        assert_eq!(ids.len(), visuals.len(), "{name}: two visuals share an id");
        let active = visuals.iter().flat_map(|v| &v.filters);
        let active = active.chain(&report.filters);
        let active = active.chain(report.pages.iter().flat_map(|p| &p.settings.filters));
        let mut kinds = std::collections::BTreeMap::new();
        for s in &skipped {
            *kinds.entry(format!("{:?}", s.code)).or_insert(0) += 1;
        }
        println!(
            "{name} | {} | {} | {} | {} | {} | {} | {} | {} | {kinds:?} | {files} | {:.1} | {took:.2}",
            i.model.tables.len(),
            i.model
                .tables
                .iter()
                .map(|t| t.measures.len())
                .sum::<usize>(),
            i.model.relationships.len(),
            report.pages.len(),
            visuals.len(),
            report.bookmarks.len(),
            report.theme.is_some(),
            active.filter(|f| f.is_active()).count(),
            bytes as f64 / 1e6,
        );
    }
}
