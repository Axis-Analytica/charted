//! The model of an export as a template has it (TMSL) and as a project has it (TMDL).
use std::collections::BTreeMap;

/// Reads both and checks that they say the same.
pub fn agree(files: &[charted_tmdl::File]) {
    let tmdl: BTreeMap<String, String> = files
        .iter()
        .filter_map(|(p, t)| {
            let (_, p) = p.split_once(".SemanticModel/definition/")?;
            Some((p.to_string(), t.clone()))
        })
        .collect();
    let tmsl = charted_tmdl::tmsl::database(files, "Shop").unwrap();
    let mut a = charted_tmdl::read::from_tmdl(&tmdl, "Shop");
    let mut b = charted_tmdl::read::from_bim(&tmsl.to_string(), "Shop").unwrap();
    let names = |im: &charted_tmdl::read::Imported| -> Vec<String> {
        im.queries.iter().map(|q| q.name.clone()).collect()
    };
    if names(&a) != names(&b) {
        // The files of a project are read by their names, whatever the model's order, and
        // a query without an id of its own gets one by its place.
        for im in [&mut a, &mut b] {
            im.queries.sort_by(|a, b| a.name.cmp(&b.name));
            im.queries.iter_mut().for_each(|q| q.id = q.name.clone());
        }
    }
    // Neither format's properties are in an order that means anything.
    for im in [&mut a, &mut b] {
        im.model.tables.sort_by(|a, b| a.name.cmp(&b.name));
        im.skipped.sort_by(|a, b| a.name.cmp(&b.name));
        for q in &mut im.queries {
            if let charted_compiler::steps::Source::PowerQuery { partitions, .. } = &mut q.source {
                partitions.iter_mut().for_each(|p| sort(&mut p.properties));
            }
            q.power_bi.iter_mut().for_each(|p| sort(&mut p.properties));
        }
    }
    assert_eq!(b.skipped, a.skipped);
    assert_eq!(b.queries, a.queries);
    assert_eq!(b.model, a.model);
}

fn sort(properties: &mut String) {
    let mut lines: Vec<&str> = properties.lines().collect();
    lines.sort_unstable();
    *properties = lines.join("\n");
}
