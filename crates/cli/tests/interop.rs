//! `charted export` and `charted import`: an Ossie round trip changes nothing, and a
//! PBIP export writes a TMDL model.

use std::process::Command;

fn charted(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_charted-headless"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

#[test]
fn ossie_round_trip_and_pbip_export() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("p");
    let p = project.display().to_string();
    let (ok, out) = charted(&["sample", "create", &p]);
    assert!(ok, "{out}");

    // A template with rows of the project's data is refused until it is asked for.
    let pbit = dir.path().join("Shop.pbit").display().to_string();
    let (ok, out) = charted(&["export", "pbit", &p, &pbit]);
    assert!(!ok && out.contains("--include-real-rows"), "{out}");
    assert!(!dir.path().join("Shop.pbit").exists());
    // Only a person at a terminal can say yes to that: this is what an agent's shell is.
    let (ok, out) = charted(&["export", "pbit", &p, &pbit, "--include-real-rows"]);
    assert!(!ok && out.contains("needs a terminal"), "{out}");
    assert!(!dir.path().join("Shop.pbit").exists());
    for (rows, says) in [("made-up", ", made up"), ("none", "Sales: 0\n")] {
        let (ok, out) = charted(&["export", "pbit", &p, &pbit, "--rows", rows]);
        assert!(ok && out.contains(says) && !out.contains("REAL"), "{out}");
        assert!(dir.path().join("Shop.pbit").exists());
    }

    let ossie = dir.path().join("model.ossie.yaml").display().to_string();
    let (ok, out) = charted(&["export", "ossie", &p, &ossie]);
    assert!(ok, "{out}");
    let (ok, out) = charted(&["import", &p, &ossie]);
    assert!(ok, "{out}");
    assert!(out.contains("0 differences"), "{out}");

    // An edited document reports what it changes, and importing applies it.
    let text = std::fs::read_to_string(&ossie)
        .unwrap()
        .replace("name: Total Sales", "name: Revenue");
    std::fs::write(&ossie, text).unwrap();
    let (ok, out) = charted(&["import", "--dry-run", &p, &ossie]);
    assert!(ok, "{out}");
    assert!(out.contains("measure Total Sales — name changed"), "{out}");
    let (ok, out) = charted(&["import", &p, &ossie]);
    assert!(ok, "{out}");
    let (_, out) = charted(&["import", "--dry-run", &p, &ossie]);
    assert!(out.contains("0 differences"), "{out}");

    // The sample's page has nothing to say; two cards that Power BI draws otherwise do.
    let mut session = charted_core::Session::open(std::path::Path::new(&p)).unwrap();
    let model = &session.project.model;
    let page = model.report.pages[1].id.clone();
    let sales = model.table_by_name("Sales").unwrap();
    let cards = (sales.measures.iter().take(2))
        .map(|m| charted_model::Change::AddVisual {
            page: page.clone(),
            visual: serde_json::from_value(serde_json::json!({
                "id": format!("card-{}", m.id),
                "visualType": "card",
                "position": { "x": 0, "y": 0, "width": 200, "height": 100, "z": 0 },
                "roles": { "values": [{ "field": { "kind": "measure", "table": sales.id, "measure": m.id } }] },
                "objects": { "label": { "position": "above" } },
            }))
            .unwrap(),
            index: None,
        })
        .collect();
    session.commit("Two cards", cards).unwrap();
    session.save().unwrap();
    drop(session);

    let pbip = dir.path().join("pbip").display().to_string();
    // What Power BI shows differently, without writing anything.
    let (ok, out) = charted(&["export", "pbip", &p, &pbip, "--check"]);
    assert!(ok, "{out}");
    assert!(
        out.contains("The report\n  - The report's colors (Pine): "),
        "{out}"
    );
    // What cards have in common is one line.
    assert_eq!(out.matches("The label above the value").count(), 1, "{out}");
    assert!(!dir.path().join("pbip").exists());
    let (ok, out) = charted(&["export", "pbip", &p, &pbip]);
    assert!(ok, "{out}");
    let report = out.find("The report's colors").unwrap();
    assert!(report < out.find("Wrote ").unwrap(), "{out}");
    let sales = std::fs::read_to_string(
        dir.path()
            .join("pbip/Harbor & Pine.SemanticModel/definition/tables/Sales.tmdl"),
    )
    .unwrap();
    assert!(sales.contains("measure Revenue ="), "{sales}");
    assert!(sales.contains("partition Sales = m"), "{sales}");
    let rels = std::fs::read_to_string(
        dir.path()
            .join("pbip/Harbor & Pine.SemanticModel/definition/relationships.tmdl"),
    )
    .unwrap();
    assert!(
        rels.contains("isActive: false"),
        "the ship-date relationship is inactive:\n{rels}"
    );
}
