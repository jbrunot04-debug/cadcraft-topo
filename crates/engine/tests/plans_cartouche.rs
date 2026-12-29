//! PLAN avec un cartouche personnalisé lu dans un fichier (lecteur de fichiers factice : le
//! moteur seul n'embarque pas les formats DXF/DWG).

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io};
use cadcraft_engine::doc::geom::Vec2;
use cadcraft_engine::doc::{Drawing, Entity, EntityKind, Handle};
use serde_json::json;

fn attdef(h: u64, tag: &str, at: Vec2) -> Entity {
    let mut s = Session::new();
    s.execute("new", &json!({ "metric": true })).unwrap();
    s.execute("attdef", &json!({ "tag": tag, "at": [at.x, at.y], "height": 3.0 })).unwrap();
    let mut e = Entity::clone(s.doc().unwrap().model.iter().next().unwrap());
    e.handle = Handle(h);
    e
}

/// Tout fichier se lit comme un cartouche de 100 × 30 avec les attributs TITRE et PLANCHE.
fn lire(_octets: &[u8], _nom: &str) -> Result<Drawing, String> {
    let mut d = Drawing::new_metric();
    d.model.push(attdef(0x50, "TITRE", Vec2::new(-90.0, 10.0)));
    d.model.push(attdef(0x51, "PLANCHE", Vec2::new(-30.0, 10.0)));
    Ok(d)
}

#[test]
fn plan_avec_un_cartouche_personnalise() {
    set_io(IoHooks { read: lire, write: |_, _| Err("pas d'écriture dans ce test".into()), plot: None });
    let dossier = std::env::temp_dir().join(format!("cadcraft-plans-{}", std::process::id()));
    std::fs::create_dir_all(&dossier).unwrap();
    let chemin = dossier.join("mon_cartouche.dxf");
    std::fs::write(&chemin, b"0\nEOF\n").unwrap();
    let chemin = chemin.to_string_lossy().to_string();

    let mut s = Session::new();
    s.execute("new", &json!({ "metric": true })).unwrap();
    s.execute("plan", &json!({ "cartouche": chemin, "titre": "Réseaux" })).unwrap();
    let l = s.doc().unwrap().layouts.iter().find(|l| l.name == "Planche 1").unwrap().clone();
    let i = l
        .entities
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Insert(i) => Some(i.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(i.block.to_ascii_lowercase(), "mon_cartouche");
    let v = |tag: &str| i.attribs.iter().find(|a| a.tag == tag).map(|a| a.text.value.clone()).unwrap_or_default();
    assert_eq!(v("TITRE"), "Réseaux");
    assert_eq!(v("PLANCHE"), "1/1");
    assert!(s.doc().unwrap().block("CARTOUCHE_GENERIQUE").is_none(), "pas de cartouche générique");

    // Un cartouche absent est refusé avant toute création.
    let avant = s.doc().unwrap().layouts.len();
    assert!(s.execute("plan", &json!({ "cartouche": dossier.join("absent.dxf").to_string_lossy() })).is_err());
    assert_eq!(s.doc().unwrap().layouts.len(), avant);
    let _ = std::fs::remove_dir_all(&dossier);
}
