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

fn mnt(s: &Session) -> Option<cadcraft_engine::doc::PolyfaceMesh> {
    entites(s).into_iter().find_map(|e| match e.kind {
        EntityKind::PolyfaceMesh(m) if e.common.layer == "MNT" => Some(m),
        _ => None,
    })
}

/// Plan z = x + 2y sur un carré 0..10 avec un point intérieur.
const PLAN: &str = "1 0 0 0\n2 10 0 10\n3 10 10 30\n4 0 10 20\n5 4 6 16\n";

#[test]
fn mnt_triangule_tous_les_points_sans_selection() {
    let mut s = Session::new();
    s.execute("topoimport", &json!({ "text": PLAN, "ordre": "MXYZ" })).unwrap();
    let r = s.execute("mnt", &json!({})).unwrap();
    assert!(r["triangles"].as_u64().unwrap() >= 3);
    assert_eq!(r["sommets"], 5);
    let m = mnt(&s).expect("un maillage sur le calque MNT");
    assert_eq!(m.faces.len() as u64, r["triangles"].as_u64().unwrap());
    assert!(m.faces.iter().all(|f| f[3] == 0 && f[..3].iter().all(|&i| i >= 1 && i as usize <= m.vertices.len())));
    s.cmdline("zoom e").ok();
    // ID lit le Z sur les arêtes du maillage : milieu de l'arête (0,0)-(4,6), z = x + 2y = 8.
    let z = s.execute("id", &json!({ "at": [2.0, 3.0] })).unwrap()["z"].as_f64().unwrap();
    assert!((z - 8.0).abs() < 1e-6, "{z}");
}

#[test]
fn mnt_respecte_une_ligne_de_rupture() {
    let mut s = Session::new();
    s.execute("topoimport", &json!({ "text": "1 0 0 0\n2 10 0 10\n3 0 10 10\n4 9 9 0\n", "ordre": "MXYZ", "etiquettes": false })).unwrap();
    let pts: Vec<String> = points(&s).iter().map(|e| e.handle.hex()).collect();
    let rupture = s
        .add_entity(EntityKind::Polyline3d(cadcraft_engine::doc::Polyline3d {
            points: vec![cadcraft_engine::geom::Vec3::new(10.0, 0.0, 10.0), cadcraft_engine::geom::Vec3::new(0.0, 10.0, 10.0)],
            closed: false,
        }))
        .unwrap();
    s.execute("mnt", &json!({ "handles": pts, "ruptures": [rupture.hex()] })).unwrap();
    let m = mnt(&s).unwrap();
    // Delaunay seul passerait par la diagonale (0,0)-(9,9) à z = 0 ; la rupture impose (5, 5, 10).
    assert!(m.vertices.iter().any(|v| (v.x - 5.0).abs() < 1e-9 && (v.y - 5.0).abs() < 1e-9 && (v.z - 10.0).abs() < 1e-9), "{:?}", m.vertices);
}

#[test]
fn mnt_refuse_des_points_alignes() {
    let mut s = Session::new();
    s.execute("topoimport", &json!({ "text": "0 0 1\n1 1 1\n2 2 1\n", "ordre": "XYZ", "etiquettes": false })).unwrap();
    let e = s.execute("mnt", &json!({})).unwrap_err().to_string();
    assert!(e.contains("MNT impossible"), "{e}");
}

fn cone_semis() -> String {
    let mut t = String::from("0 0 0 10\n");
    for i in 0..16 {
        let a = i as f64 * std::f64::consts::TAU / 16.0;
        t.push_str(&format!("{} {:.6} {:.6} 0\n", i + 1, 10.0 * a.cos(), 10.0 * a.sin()));
    }
    t
}

fn polylignes(s: &Session) -> Vec<(String, f64, bool)> {
    entites(s)
        .into_iter()
        .filter_map(|e| if let EntityKind::LwPolyline(p) = &e.kind { Some((e.common.layer.clone(), p.elevation, p.closed)) } else { None })
        .collect()
}

#[test]
fn courbes_range_maitresses_et_normales_avec_leur_altitude() {
    let mut s = Session::new();
    s.execute("topoimport", &json!({ "text": cone_semis(), "ordre": "MXYZ", "etiquettes": false })).unwrap();
    s.execute("mnt", &json!({})).unwrap();
    let r = s.execute("courbes", &json!({ "equidistance": 2.0, "maitresse": 2 })).unwrap();
    assert_eq!(r["normales"], 2);
    assert_eq!(r["maitresses"], 2);
    let pl = polylignes(&s);
    assert_eq!(pl.len(), 4);
    assert!(pl.iter().all(|(_, _, fermee)| *fermee));
    let calque = |z: f64| pl.iter().find(|(_, e, _)| *e == z).map(|(c, _, _)| c.clone()).unwrap();
    assert_eq!(calque(4.0), "COURBES_MAITRESSES");
    assert_eq!(calque(8.0), "COURBES_MAITRESSES");
    assert_eq!(calque(2.0), "COURBES_NORMALES");
    assert_eq!(calque(6.0), "COURBES_NORMALES");
    let t = textes(&s);
    assert!(t.contains(&("COURBES_MAITRESSES".into(), "4".into())), "{t:?}");
    assert!(t.contains(&("COURBES_MAITRESSES".into(), "8".into())), "{t:?}");
    assert_eq!(t.len(), 2, "cotes seulement sur les maîtresses");
}

#[test]
fn courbes_exige_une_equidistance_positive_et_un_mnt() {
    let mut s = Session::new();
    assert!(s.execute("courbes", &json!({ "equidistance": 1.0 })).is_err(), "pas de MNT");
    s.execute("topoimport", &json!({ "text": cone_semis(), "ordre": "MXYZ", "etiquettes": false })).unwrap();
    s.execute("mnt", &json!({})).unwrap();
    assert!(s.execute("courbes", &json!({ "equidistance": 0.0 })).is_err());
    assert!(s.execute("courbes", &json!({})).is_err());
}

#[test]
fn altimnt_interpole_dans_une_face() {
    let mut s = Session::new();
    s.execute("topoimport", &json!({ "text": PLAN, "ordre": "MXYZ", "etiquettes": false })).unwrap();
    s.execute("mnt", &json!({})).unwrap();
    let z = s.execute("altimnt", &json!({ "at": [3.0, 4.0] })).unwrap()["z"].as_f64().unwrap();
    assert!((z - 11.0).abs() < 1e-9, "{z}");
    assert!(s.log.iter().any(|l| l.contains("Z = 11.000")), "{:?}", s.log.last());
    assert!(textes(&s).is_empty());
}

#[test]
fn altimnt_peut_poser_l_etiquette() {
    let mut s = Session::new();
    s.execute("topoimport", &json!({ "text": PLAN, "ordre": "MXYZ", "etiquettes": false })).unwrap();
    s.execute("mnt", &json!({})).unwrap();
    s.execute("altimnt", &json!({ "at": [3.0, 4.0], "etiquette": true })).unwrap();
    assert_eq!(textes(&s), vec![("TOPO_ALT".to_string(), "11.00".to_string())]);
}

#[test]
fn altimnt_refuse_un_point_hors_du_mnt() {
    let mut s = Session::new();
    s.execute("topoimport", &json!({ "text": PLAN, "ordre": "MXYZ", "etiquettes": false })).unwrap();
    s.execute("mnt", &json!({})).unwrap();
    let e = s.execute("altimnt", &json!({ "at": [50.0, 50.0] })).unwrap_err().to_string();
    assert!(e.contains("hors du MNT"), "{e}");
}

// ---------- au clavier / au menu (invites) ----------

#[test]
fn topoimport_au_clavier_demande_le_fichier() {
    let dir = crate::temp_dir::TempDir::new("topo");
    let chemin = dir.file("semis.txt", SEMIS);
    let mut s = Session::new();
    s.cmdline("topoimport").unwrap();
    s.cmdline(&chemin).unwrap();
    assert_eq!(points(&s).len(), 3);
}

#[test]
fn courbes_au_clavier_demande_l_equidistance_puis_la_maitresse() {
    let mut s = Session::new();
    s.execute("topoimport", &json!({ "text": cone_semis(), "ordre": "MXYZ", "etiquettes": false })).unwrap();
    s.cmdline("mnt").unwrap();
    s.cmdline("courbes").unwrap();
    s.cmdline("2").unwrap();
    s.cmdline("2").unwrap();
    let pl = polylignes(&s);
    assert_eq!(pl.len(), 4);
    assert_eq!(pl.iter().filter(|(c, _, _)| c == "COURBES_MAITRESSES").count(), 2);
}

#[test]
fn altimnt_au_clavier_donne_le_z_de_chaque_point_jusqu_a_entree() {
    let mut s = Session::new();
    s.execute("topoimport", &json!({ "text": PLAN, "ordre": "MXYZ", "etiquettes": false })).unwrap();
    s.execute("mnt", &json!({})).unwrap();
    s.cmdline("altimnt").unwrap();
    s.cmdline("3,4").unwrap();
    s.cmdline("2,3").unwrap();
    assert!(s.log.iter().any(|l| l.contains("Z = 11.000")), "{:?}", s.log);
    assert!(s.log.iter().any(|l| l.contains("Z = 8.000")), "{:?}", s.log);
    s.cmdline("50,50").unwrap();
    assert!(s.log.iter().any(|l| l.contains("hors du MNT")), "{:?}", s.log);
}

// ---------- retours de relecture ----------

#[test]
fn courbes_refuse_une_equidistance_qui_donnerait_trop_de_courbes() {
    let mut s = Session::new();
    s.execute("topoimport", &json!({ "text": cone_semis(), "ordre": "MXYZ", "etiquettes": false })).unwrap();
    s.execute("mnt", &json!({})).unwrap();
    let e = s.execute("courbes", &json!({ "equidistance": 1e-5 })).unwrap_err().to_string();
    assert!(e.contains("trop de courbes"), "{e}");
    assert!(polylignes(&s).is_empty());
}

#[test]
fn topoimport_au_clavier_reconnait_un_fichier_xyz() {
    let dir = crate::temp_dir::TempDir::new("topo");
    let chemin = dir.file("xyz.txt", "700000.0 6600000.0 10.5\n700010.0 6600000.0 11.0\n700000.0 6600010.0 12.0\n");
    let mut s = Session::new();
    s.cmdline("topoimport").unwrap();
    s.cmdline(&chemin).unwrap();
    assert_eq!(points(&s).len(), 3, "{:?}", s.log.iter().rev().take(3).collect::<Vec<_>>());
}

#[test]
fn un_doublon_sans_matricule_cite_la_ligne_du_premier() {
    let mut s = Session::new();
    let r = s.execute("topoimport", &json!({ "text": "0 0 1\n0 0 2\n", "ordre": "XYZ" })).unwrap();
    assert!(r["ignorees"][0]["raison"].as_str().unwrap().contains("ligne 1"), "{r}");
}
