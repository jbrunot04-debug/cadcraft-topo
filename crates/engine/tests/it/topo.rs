//! Fonctions topo : import de semis (TOPOIMPORT), MNT, courbes de niveau, altitude sur MNT.

use cadcraft_engine::Session;
use cadcraft_engine::doc::{Entity, EntityKind};
use serde_json::json;

fn entites(s: &Session) -> Vec<Entity> {
    s.doc().unwrap().model.iter().map(|e| (**e).clone()).collect()
}

fn points(s: &Session) -> Vec<Entity> {
    entites(s).into_iter().filter(|e| matches!(e.kind, EntityKind::Point(_))).collect()
}

fn textes(s: &Session) -> Vec<(String, String)> {
    entites(s)
        .into_iter()
        .filter_map(|e| if let EntityKind::Text(t) = &e.kind { Some((e.common.layer.clone(), t.value.clone())) } else { None })
        .collect()
}

const SEMIS: &str = "1;100.0;200.0;50.5;ARB\n2;110.0;200.0;51.25;bor\n3;100.0;210.0;49.0;ARB\n";

#[test]
fn topoimport_cree_les_points_3d_sur_le_calque_de_leur_code() {
    let mut s = Session::new();
    let r = s.execute("topoimport", &json!({ "text": SEMIS, "etiquettes": false })).unwrap();
    assert_eq!(r["lues"], 3);
    assert_eq!(r["importees"], 3);
    let pts = points(&s);
    assert_eq!(pts.len(), 3);
    let z: Vec<f64> = pts.iter().map(|e| if let EntityKind::Point(p) = &e.kind { p.p.z } else { 0.0 }).collect();
    assert!(z.contains(&51.25) && z.contains(&49.0));
    let calques: Vec<&str> = pts.iter().map(|e| e.common.layer.as_str()).collect();
    assert_eq!(calques.iter().filter(|c| **c == "TOPO_ARB").count(), 2);
    assert!(calques.contains(&"TOPO_BOR"), "{calques:?}");
    assert!(textes(&s).is_empty());
}

#[test]
fn topoimport_etiquette_matricule_et_altitude() {
    let mut s = Session::new();
    s.execute("topoimport", &json!({ "text": SEMIS })).unwrap();
    let t = textes(&s);
    assert_eq!(t.len(), 6);
    assert!(t.contains(&("TOPO_MAT".into(), "2".into())));
    assert!(t.contains(&("TOPO_ALT".into(), "50.50".into())));
}

#[test]
fn topoimport_ecarte_les_doublons_au_millimetre() {
    let mut s = Session::new();
    let r = s.execute("topoimport", &json!({ "text": "1 0 0 10\n2 0.0005 0 11\n3 5 5 12\n", "ordre": "MXYZ" })).unwrap();
    assert_eq!(r["importees"], 2);
    let ign = r["ignorees"].as_array().unwrap();
    assert_eq!(ign.len(), 1);
    assert_eq!(ign[0]["ligne"], 2);
    assert!(ign[0]["raison"].as_str().unwrap().contains("doublon"));
    assert_eq!(points(&s).len(), 2);
}

#[test]
fn topoimport_sans_code_va_sur_topo_points() {
    let mut s = Session::new();
    s.execute("topoimport", &json!({ "text": "0 0 1\n", "ordre": "XYZ", "etiquettes": false })).unwrap();
    assert_eq!(points(&s)[0].common.layer, "TOPO_POINTS");
}

#[test]
fn topoimport_refuse_un_fichier_sans_point_valide() {
    let mut s = Session::new();
    assert!(s.execute("topoimport", &json!({ "text": "MAT;X;Y;Z\n" })).is_err());
    assert!(s.execute("topoimport", &json!({})).is_err());
}
