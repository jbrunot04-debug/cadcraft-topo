//! Mise en page : fiche projet (PLANPROJET), planches (PLAN, PLANSERIE), indices (PLANINDICE),
//! PDF (PLANPDF).

use cadcraft_engine::Session;
use serde_json::{Value, json};

fn session_metrique() -> Session {
    let mut s = Session::new();
    s.execute("new", &json!({ "metric": true })).unwrap();
    s
}

#[test]
fn planprojet_ecrit_puis_relit_la_fiche() {
    let mut s = session_metrique();
    let r = s.execute("planprojet", &json!({ "champs": { "COMMUNE": "Rennes", "maitre_ouvrage": "Ville de Rennes" } })).unwrap();
    assert_eq!(r["fiche"]["COMMUNE"], "Rennes");
    let r = s.execute("planprojet", &json!({})).unwrap();
    assert_eq!(r["fiche"]["COMMUNE"], "Rennes");
    assert_eq!(r["fiche"]["MAITRE_OUVRAGE"], "Ville de Rennes", "étiquette sans casse");
}

#[test]
fn planprojet_propose_des_systemes_par_defaut() {
    let mut s = session_metrique();
    let r = s.execute("planprojet", &json!({})).unwrap();
    assert_eq!(r["fiche"]["ALTIMETRIE"], "NGF-IGN69");
    assert!(r["fiche"]["SYSTEME"].as_str().unwrap().contains("RGF93"));
    assert_eq!(r["fiche"].as_object().unwrap().len(), 8);
}

#[test]
fn planprojet_refuse_un_champ_inconnu() {
    let mut s = session_metrique();
    let e = s.execute("planprojet", &json!({ "champs": { "COULEUR": "bleu" } })).unwrap_err().to_string();
    assert!(e.contains("COULEUR"), "{e}");
}

#[test]
fn planprojet_au_clavier_garde_les_valeurs_sur_entree() {
    let mut s = session_metrique();
    s.execute("planprojet", &json!({ "champs": { "COMMUNE": "Rennes" } })).unwrap();
    s.cmdline("planprojet").unwrap();
    s.cmdline("Département 35").unwrap(); // maître d'ouvrage
    for _ in 0..7 {
        s.cmdline("").unwrap();
    }
    let r: Value = s.execute("planprojet", &json!({})).unwrap();
    assert_eq!(r["fiche"]["MAITRE_OUVRAGE"], "Département 35");
    assert_eq!(r["fiche"]["COMMUNE"], "Rennes");
}

// ---------- PLAN ----------

use cadcraft_engine::doc::{EntityKind, Insert, Viewport};
use cadcraft_engine::geom::Vec2;

fn presentation<'a>(s: &'a Session, nom: &str) -> &'a cadcraft_engine::doc::Layout {
    s.doc().unwrap().layouts.iter().find(|l| l.name == nom).expect("présentation créée")
}

fn fenetre(s: &Session, nom: &str) -> Viewport {
    presentation(s, nom)
        .entities
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Viewport(v) if !v.is_sheet() => Some(v.clone()),
            _ => None,
        })
        .expect("une fenêtre")
}

fn cartouche(s: &Session, nom: &str) -> Insert {
    presentation(s, nom)
        .entities
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Insert(i) if i.attribs.iter().any(|a| a.tag == "PLANCHE") => Some(i.clone()),
            _ => None,
        })
        .expect("un cartouche")
}

fn attr(i: &Insert, tag: &str) -> String {
    i.attribs.iter().find(|a| a.tag == tag).map(|a| a.text.value.clone()).unwrap_or_default()
}

fn cadres(s: &Session) -> Vec<Vec<Vec2>> {
    s.doc()
        .unwrap()
        .model
        .iter()
        .filter(|e| e.common.layer == "PLAN_CADRES")
        .filter_map(|e| match &e.kind {
            EntityKind::LwPolyline(p) if p.closed => Some(p.vertices.iter().map(|v| v.p).collect()),
            _ => None,
        })
        .collect()
}

#[test]
fn plan_cree_une_planche_a3_au_1_500() {
    let mut s = session_metrique();
    s.execute("planprojet", &json!({ "champs": { "COMMUNE": "Rennes" } })).unwrap();
    let r = s.execute("plan", &json!({ "centre": [100.0, 100.0], "format": "A3", "echelle": 500, "titre": "Plan topographique" })).unwrap();
    assert_eq!(r["presentation"], "Planche 1");
    let l = presentation(&s, "Planche 1");
    assert!(l.page.landscape || l.page.width_mm > l.page.height_mm, "paysage");
    assert_eq!((l.page.width_mm.min(l.page.height_mm), l.page.width_mm.max(l.page.height_mm)), (297.0, 420.0));
    let v = fenetre(&s, "Planche 1");
    assert!((v.scale() - 2.0).abs() < 1e-9, "1/500 en mètres : 2 mm par mètre");
    assert!(v.view_center.dist(Vec2::new(100.0, 100.0)) < 1e-9);
    assert!(v.locked);
    let c = cartouche(&s, "Planche 1");
    assert_eq!(attr(&c, "ECHELLE"), "1/500");
    assert_eq!(attr(&c, "FORMAT"), "A3");
    assert_eq!(attr(&c, "PLANCHE"), "1/1");
    assert_eq!(attr(&c, "COMMUNE"), "Rennes");
    assert_eq!(attr(&c, "TITRE"), "Plan topographique");
    assert_eq!(attr(&c, "INDICE"), "A");
    let cs = cadres(&s);
    assert_eq!(cs.len(), 1);
    let xs: Vec<f64> = cs[0].iter().map(|p| p.x).collect();
    let ys: Vec<f64> = cs[0].iter().map(|p| p.y).collect();
    let larg = xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min);
    let haut = ys.iter().cloned().fold(f64::MIN, f64::max) - ys.iter().cloned().fold(f64::MAX, f64::min);
    assert!((larg - 200.0).abs() < 1e-6 && (haut - 138.5).abs() < 1e-6, "{larg} × {haut}");
}

#[test]
fn un_deuxieme_plan_renumerote_les_planches() {
    let mut s = session_metrique();
    s.execute("plan", &json!({ "centre": [0.0, 0.0] })).unwrap();
    let r = s.execute("plan", &json!({ "centre": [500.0, 0.0] })).unwrap();
    assert_eq!(r["presentation"], "Planche 2");
    assert_eq!(attr(&cartouche(&s, "Planche 1"), "PLANCHE"), "1/2");
    assert_eq!(attr(&cartouche(&s, "Planche 2"), "PLANCHE"), "2/2");
}

#[test]
fn le_cadre_tourne_tombe_sur_la_fenetre() {
    let mut s = session_metrique();
    s.execute("plan", &json!({ "centre": [700000.0, 6600000.0], "rotation": 30.0, "format": "A4", "orientation": "portrait", "echelle": 200 }))
        .unwrap();
    let v = fenetre(&s, "Planche 1");
    let coins_fenetre =
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b)| Vec2::new(v.center.x + a * v.width / 2.0, v.center.y + b * v.height / 2.0));
    for p in &cadres(&s)[0] {
        let q = v.model_to_paper(*p);
        assert!(coins_fenetre.iter().any(|c| c.dist(q) < 1e-6), "{q:?} hors des coins {coins_fenetre:?}");
    }
}

#[test]
fn plan_refuse_une_echelle_ou_un_format_invalide_sans_rien_creer() {
    let mut s = session_metrique();
    let avant = s.doc().unwrap().layouts.len();
    for p in [json!({ "echelle": 0 }), json!({ "echelle": -5 }), json!({ "format": "B5" }), json!({ "orientation": "biais" })] {
        assert!(s.execute("plan", &p).is_err(), "{p}");
    }
    assert_eq!(s.doc().unwrap().layouts.len(), avant);
    assert!(cadres(&s).is_empty());
}

#[test]
fn planprojet_met_a_jour_les_cartouches_et_survit_a_la_purge() {
    let mut s = session_metrique();
    s.execute("plan", &json!({})).unwrap();
    let r = s.execute("planprojet", &json!({ "champs": { "DOSSIER": "2026-042" } })).unwrap();
    assert_eq!(r["cartouches"], 1);
    assert_eq!(attr(&cartouche(&s, "Planche 1"), "DOSSIER"), "2026-042");
    s.doc_mut().unwrap().blocks.remove("FICHE_PROJET");
    let r = s.execute("planprojet", &json!({})).unwrap();
    assert_eq!(r["fiche"]["DOSSIER"], "2026-042", "relue depuis le cartouche");
}

// ---------- habillage ----------

fn sur_calque<'a>(s: &'a Session, nom: &str, calque: &str) -> Vec<&'a EntityKind> {
    presentation(s, nom).entities.iter().filter(|e| e.common.layer == calque).map(|e| &e.kind).collect()
}

fn nord(s: &Session) -> Option<Insert> {
    presentation(s, "Planche 1").entities.iter().find_map(|e| match &e.kind {
        EntityKind::Insert(i) if i.block == "NORD_GENERIQUE" => Some(i.clone()),
        _ => None,
    })
}

#[test]
fn la_fleche_du_nord_suit_la_rotation() {
    let mut s = session_metrique();
    s.execute("plan", &json!({})).unwrap();
    assert!(nord(&s).unwrap().rotation.abs() < 1e-12);
    let mut s = session_metrique();
    s.execute("plan", &json!({ "rotation": 30.0 })).unwrap();
    assert!((nord(&s).unwrap().rotation + 30f64.to_radians()).abs() < 1e-12);
}

#[test]
fn l_echelle_graphique_a_une_longueur_ronde() {
    let mut s = session_metrique();
    s.execute("plan", &json!({ "echelle": 500 })).unwrap();
    let textes: Vec<String> = sur_calque(&s, "Planche 1", "PLAN_HABILLAGE")
        .into_iter()
        .filter_map(|k| match k {
            EntityKind::Text(t) => Some(t.value.clone()),
            _ => None,
        })
        .collect();
    assert!(textes.iter().any(|t| t == "0"), "{textes:?}");
    // 1/500 : 50 mm de papier = 25 m → 50 m (100 mm), le plus petit pas 1-2-5 d'au moins 50 mm.
    assert!(textes.iter().any(|t| t == "50 m"), "{textes:?}");
    assert!(sur_calque(&s, "Planche 1", "PLAN_HABILLAGE").iter().any(|k| matches!(k, EntityKind::Solid(_))));
}

#[test]
fn le_carroyage_reste_dans_la_fenetre_hors_du_cartouche() {
    let mut s = session_metrique();
    s.execute("plan", &json!({ "centre": [700_123.0, 6_600_077.0], "rotation": 12.0, "echelle": 1000 })).unwrap();
    let v = fenetre(&s, "Planche 1");
    let c = cartouche(&s, "Planche 1");
    let (cx, cy) = (c.insert.x, c.insert.y);
    let dans_cartouche = |p: Vec2| p.x > cx - 180.0 && p.x < cx && p.y > cy && p.y < cy + 62.0;
    let mut croix = 0;
    let mut cotes = 0;
    for k in sur_calque(&s, "Planche 1", "PLAN_CARROYAGE") {
        match k {
            EntityKind::Line(l) => {
                croix += 1;
                for p in [l.a, l.b] {
                    let p = Vec2::new(p.x, p.y);
                    assert!((p.x - v.center.x).abs() <= v.width / 2.0 + 1e-9 && (p.y - v.center.y).abs() <= v.height / 2.0 + 1e-9, "{p:?}");
                    assert!(!dans_cartouche(p), "croisillon sous le cartouche : {p:?}");
                }
            }
            EntityKind::Text(t) => {
                cotes += 1;
                assert!(t.value.chars().filter(char::is_ascii_digit).count() >= 6, "{}", t.value);
            }
            _ => {}
        }
    }
    assert!(croix >= 4, "{croix} traits");
    assert!(cotes >= 2, "{cotes} coordonnées");
}

#[test]
fn l_habillage_se_desactive() {
    let mut s = session_metrique();
    s.execute("plan", &json!({ "carroyage": false, "nord": false, "echelleGraphique": false })).unwrap();
    assert!(sur_calque(&s, "Planche 1", "PLAN_CARROYAGE").is_empty());
    assert!(nord(&s).is_none());
    assert!(!sur_calque(&s, "Planche 1", "PLAN_HABILLAGE").iter().any(|k| matches!(k, EntityKind::Solid(_))));
}
