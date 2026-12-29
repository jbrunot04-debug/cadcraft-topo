//! Mise en page des plans : fiche projet (PLANPROJET), planches (PLAN, PLANSERIE), indices
//! (PLANINDICE) et PDF (PLANPDF).

mod cartouche;
mod habillage;

use std::collections::BTreeMap;

use cadcraft_doc::{EntityKind, HAlign, Handle, LwPolyline, Space, Text, VAlign};
use cadcraft_geom::topo::plan::format_papier;
use cadcraft_geom::{PolyVertex, Vec2, Vec3};
use serde_json::{Value, json};

use super::{CommandSpec, bad, bool_or, point_param, str_param};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};
use cartouche::{BLOC_CARTOUCHE, CHAMPS_FICHE, attributs, cartouches, definir_cartouche_generique, ecrire_fiche, fiche, libelle, majer_attributs};

pub(crate) const CALQUE_CADRES: &str = "PLAN_CADRES";
pub(crate) const CALQUE_HABILLAGE: &str = "PLAN_HABILLAGE";
pub(crate) const CALQUE_CARTOUCHE: &str = "PLAN_CARTOUCHE";
pub(crate) const CALQUE_FENETRES: &str = "PLAN_FENETRES";
/// Distance de la bordure au bord de la feuille (mm).
pub(crate) const MARGE: f64 = 10.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("planprojet", "Project Sheet Data", run_planprojet)
            .menu(&["Tools", "Plans", "Project Sheet Data"])
            .params("{champs?: {MAITRE_OUVRAGE|COMMUNE|OPERATION|DOSSIER|DESSINATEUR|PHASE|SYSTEME|ALTIMETRIE: valeur}} → {fiche, cartouches: nombre de cartouches mis à jour}")
            .interactive(|s| Ok(Box::new(PlanProjetM { fiche: fiche(s), i: 0 }))),
        CommandSpec::new("plan", "New Plan Sheet", run_plan)
            .menu(&["Tools", "Plans", "New Plan Sheet"])
            .params(
                "{centre?: [x,y] (défaut : centre de l'emprise), format?: A4|A3|A2|A1|A0 (défaut A3), orientation?: paysage|portrait (défaut paysage), echelle?: E pour 1/E, unités du dessin en mètres (défaut 500), rotation?: degrés, titre?, cartouche?: chemin DXF/DWG (base au coin bas-droit ; défaut : générique), carroyage?, nord?, echelleGraphique?: bool (défaut true)} → {presentation, fenetre, cartouche, cadre, planche}",
            ),
    ]
}

/// Les réglages d'une planche, validés avant toute création.
#[derive(Clone, Debug)]
pub(crate) struct OptionsPlan {
    pub format: String,
    pub paysage: bool,
    /// Le dénominateur de l'échelle (500 pour 1/500).
    pub echelle: f64,
    pub titre: String,
    pub cartouche: Option<String>,
    pub carroyage: bool,
    pub nord: bool,
    pub barre: bool,
}

impl OptionsPlan {
    pub(crate) fn depuis_json(cmd: &str, p: &Value) -> Result<Self> {
        let format = str_param(p, "format").unwrap_or("A3").trim().to_ascii_uppercase();
        let paysage = match str_param(p, "orientation").map(|o| o.trim().to_ascii_lowercase()) {
            None => true,
            Some(o) if o == "paysage" || o == "landscape" => true,
            Some(o) if o == "portrait" => false,
            Some(o) => return Err(bad(cmd, format!("orientation inconnue : {o} (paysage ou portrait)"))),
        };
        if format_papier(&format, paysage).is_none() {
            return Err(bad(cmd, format!("format inconnu : {format} (A4, A3, A2, A1 ou A0)")));
        }
        let echelle = match p.get("echelle") {
            None | Some(Value::Null) => 500.0,
            Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
            Some(Value::String(t)) => {
                let t = t.trim();
                let t = t.strip_prefix("1/").or_else(|| t.strip_prefix("1:")).unwrap_or(t);
                t.trim().parse::<f64>().unwrap_or(f64::NAN)
            }
            Some(v) => return Err(bad(cmd, format!("`echelle` doit être un nombre (500 pour 1/500), reçu {v}"))),
        };
        if !(echelle.is_finite() && (1.0..=1_000_000.0).contains(&echelle)) {
            return Err(bad(cmd, "l'échelle doit être comprise entre 1/1 et 1/1 000 000 (`echelle`: 500 pour 1/500)"));
        }
        let cartouche = str_param(p, "cartouche").map(str::trim).filter(|c| !c.is_empty()).map(str::to_string);
        if let Some(_c) = &cartouche {
            #[cfg(not(target_arch = "wasm32"))]
            {
                crate::file_access::check_read(_c).map_err(|e| bad(cmd, e))?;
                if !std::path::Path::new(_c).is_file() {
                    return Err(bad(cmd, format!("cartouche introuvable : {_c}")));
                }
            }
            #[cfg(target_arch = "wasm32")]
            return Err(bad(cmd, "les cartouches personnalisés ne sont pas disponibles sur le web"));
        }
        Ok(OptionsPlan {
            format,
            paysage,
            echelle,
            titre: str_param(p, "titre").unwrap_or("").to_string(),
            cartouche,
            carroyage: bool_or(p, "carroyage", true),
            nord: bool_or(p, "nord", true),
            barre: bool_or(p, "echelleGraphique", true),
        })
    }

    /// Millimètres de papier par mètre du dessin.
    pub(crate) fn facteur(&self) -> f64 {
        1000.0 / self.echelle
    }

    /// La feuille (largeur, hauteur) en mm.
    pub(crate) fn feuille(&self) -> (f64, f64) {
        format_papier(&self.format, self.paysage).unwrap_or((420.0, 297.0))
    }

    /// « 1/500 ».
    pub(crate) fn texte_echelle(&self) -> String {
        format!("1/{}", trim_nombre(self.echelle))
    }
}

fn trim_nombre(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 { format!("{:.0}", v.round()) } else { format!("{v}") }
}

fn date_du_jour() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    return chrono::Local::now().format("%d/%m/%Y").to_string();
    #[cfg(target_arch = "wasm32")]
    String::new()
}

fn nom_libre(s: &Session) -> Result<String> {
    let d = s.doc()?;
    (1..=100_000).map(|i| format!("Planche {i}")).find(|n| d.layout(n).is_none()).ok_or_else(|| bad("plan", "trop de planches"))
}

fn rectangle(c: Vec2, demi: Vec2, rotation: f64) -> Vec<Vec2> {
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|&(a, b)| c + Vec2::new(a * demi.x, b * demi.y).rotate(rotation)).collect()
}

fn polyligne(pts: &[Vec2]) -> EntityKind {
    EntityKind::LwPolyline(LwPolyline {
        vertices: pts.iter().map(|p| PolyVertex::new(*p)).collect(),
        closed: true,
        const_width: 0.0,
        elevation: 0.0,
        plinegen: false,
    })
}

pub(crate) fn texte(at: Vec2, hauteur: f64, valeur: &str, rotation: f64, h: HAlign, v: VAlign) -> EntityKind {
    let insert = Vec3::new(at.x, at.y, 0.0);
    let gauche = h == HAlign::Left && v == VAlign::Baseline;
    EntityKind::Text(Text {
        insert,
        align_pt: if gauche { None } else { Some(insert) },
        height: hauteur,
        value: valeur.to_string(),
        rotation,
        width_factor: 1.0,
        oblique: 0.0,
        style: "Standard".into(),
        halign: h,
        valign: v,
        backwards: false,
        upside_down: false,
    })
}

/// Ajoute `kind` dans l'espace `space` sur le calque `calque` (créé au besoin).
pub(crate) fn ajouter(s: &mut Session, space: &Space, calque: &str, kind: EntityKind) -> Result<Handle> {
    let mut common = s.current_common();
    common.layer = calque.to_string();
    let h = s.doc_mut()?.add(space, common, kind)?;
    s.touch();
    Ok(h)
}

/// Crée une planche : présentation, bordure, fenêtre à l'échelle tournée de `rotation` (radians),
/// cartouche rempli, cadre dans l'objet ; puis renumérote toutes les planches.
pub(crate) fn creer_planche(s: &mut Session, o: &OptionsPlan, centre: Vec2, rotation: f64) -> Result<Value> {
    const CMD: &str = "plan";
    if !centre.is_finite() || !rotation.is_finite() {
        return Err(bad(CMD, "centre ou rotation invalide"));
    }
    let (w, h) = o.feuille();
    let f = o.facteur();
    let nom = nom_libre(s)?;
    let papier = Space::Paper(nom.clone());

    // PHASE 1 : la présentation et sa mise en page (sans marge, en mm).
    s.execute("layout.new", &json!({ "name": nom, "viewport": false }))?;
    s.execute("pagesetup", &json!({ "layout": nom, "paper": o.format, "landscape": o.paysage, "paperUnits": "mm", "margins": [0, 0, 0, 0], "plotArea": "layout", "scale": 1 }))?;
    s.execute("layout.set", &json!({ "name": nom }))?;

    // PHASE 2 : bordure et fenêtre.
    let (bas_gauche, haut_droit) = (Vec2::new(MARGE, MARGE), Vec2::new(w - MARGE, h - MARGE));
    ajouter(s, &papier, CALQUE_HABILLAGE, polyligne(&[bas_gauche, Vec2::new(haut_droit.x, MARGE), haut_droit, Vec2::new(MARGE, haut_droit.y)]))?;
    let r = s.execute("mview", &json!({ "layout": nom, "p1": [bas_gauche.x, bas_gauche.y], "p2": [haut_droit.x, haut_droit.y] }))?;
    let vp = r["viewports"].get(0).and_then(Value::as_str).and_then(Handle::parse_hex).ok_or_else(|| bad(CMD, "la fenêtre n'a pas été créée"))?;
    let hauteur_vue = (haut_droit.y - bas_gauche.y) / f;
    s.doc_mut()?.ensure_layer(CALQUE_FENETRES);
    s.doc_mut()?.modify_entity(vp, |e| {
        e.common.layer = CALQUE_FENETRES.to_string();
        if let EntityKind::Viewport(v) = &mut e.kind {
            v.view_center = centre;
            v.view_height = hauteur_vue;
            v.twist = -rotation;
            v.locked = true;
        }
    })?;

    // PHASE 3 : le cartouche, rempli avec la fiche et les champs de la planche.
    let mut valeurs = fiche(s);
    let date = date_du_jour();
    valeurs.insert("TITRE".into(), o.titre.clone());
    valeurs.insert("ECHELLE".into(), o.texte_echelle());
    valeurs.insert("FORMAT".into(), o.format.clone());
    valeurs.insert("DATE".into(), date.clone());
    valeurs.insert("INDICE".into(), "A".into());
    let auteur = valeurs.get("DESSINATEUR").cloned().unwrap_or_default();
    valeurs.insert("REV1".into(), ligne_revision("A", &date, "Première diffusion", &auteur));
    valeurs.insert("PLANCHE".into(), "1/1".into());
    let at = [haut_droit.x, MARGE];
    let r = match &o.cartouche {
        Some(chemin) => {
            let nom_bloc = std::path::Path::new(chemin).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "CARTOUCHE".into());
            s.execute("insert", &json!({ "name": nom_bloc, "file": chemin, "at": at, "attribs": valeurs }))?
        }
        None => {
            definir_cartouche_generique(s)?;
            s.execute("insert", &json!({ "name": BLOC_CARTOUCHE, "at": at, "attribs": valeurs }))?
        }
    };
    let hc = r["handle"].as_str().and_then(Handle::parse_hex).ok_or_else(|| bad(CMD, "le cartouche n'a pas été inséré"))?;
    s.doc_mut()?.ensure_layer(CALQUE_CARTOUCHE);
    s.doc_mut()?.modify_entity(hc, |e| e.common.layer = CALQUE_CARTOUCHE.to_string())?;

    // PHASE 3 bis : l'habillage, autour du cartouche.
    let (fenetre, zone_cartouche) = {
        let d = s.doc()?;
        let fenetre = match d.entity(vp).map(|e| &e.kind) {
            Some(EntityKind::Viewport(v)) => v.clone(),
            _ => return Err(bad(CMD, "la fenêtre a disparu")),
        };
        let zone = d.entity(hc).map(|e| cadcraft_doc::entity_bounds(d, e, 0)).filter(|b| !b.is_empty()).unwrap_or_else(|| {
            cadcraft_geom::Bounds2::new(
                Vec2::new(at[0] - cartouche::LARGEUR_CARTOUCHE, at[1]),
                Vec2::new(at[0], at[1] + cartouche::HAUTEUR_CARTOUCHE),
            )
        });
        (fenetre, zone)
    };
    habillage::habiller(s, &nom, &fenetre, &[zone_cartouche.expand(2.0)], o)?;

    // PHASE 4 : le cadre dans l'objet, numéroté.
    let demi = Vec2::new((haut_droit.x - bas_gauche.x) / f / 2.0, hauteur_vue / 2.0);
    let coins = rectangle(centre, demi, rotation);
    let cadre = ajouter(s, &Space::Model, CALQUE_CADRES, polyligne(&coins))?;
    let numero = nom.trim_start_matches("Planche ").to_string();
    let haut_gauche = coins[3] + Vec2::new(3.0 / f, -8.0 / f).rotate(rotation);
    ajouter(s, &Space::Model, CALQUE_CADRES, texte(haut_gauche, 6.0 / f, &numero, rotation, HAlign::Left, VAlign::Baseline))?;

    let n = renumeroter(s)?;
    let planche = attributs(s, hc).get("PLANCHE").cloned().unwrap_or_default();
    Ok(json!({ "presentation": nom, "fenetre": vp.hex(), "cartouche": hc.hex(), "cadre": cadre.hex(), "planche": planche, "planches": n }))
}

pub(crate) fn ligne_revision(indice: &str, date: &str, objet: &str, auteur: &str) -> String {
    [indice, date, objet, auteur].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" - ")
}

/// Écrit « i/N » dans le champ PLANCHE de chaque cartouche, dans l'ordre des onglets.
pub(crate) fn renumeroter(s: &mut Session) -> Result<usize> {
    let cs = cartouches(s);
    let n = cs.len();
    for (i, (_, h)) in cs.into_iter().enumerate() {
        majer_attributs(s, h, &BTreeMap::from([("PLANCHE".to_string(), format!("{}/{n}", i + 1))]))?;
    }
    Ok(n)
}

fn centre_par_defaut(s: &Session) -> Result<Vec2> {
    let e = s.doc()?.extents(&Space::Model);
    Ok(if e.is_empty() || !e.center().is_finite() { Vec2::ZERO } else { e.center() })
}

fn run_plan(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "plan";
    let o = OptionsPlan::depuis_json(CMD, p)?;
    let rotation = match p.get("rotation") {
        None | Some(Value::Null) => 0.0,
        Some(v) => v.as_f64().filter(|r| r.is_finite()).ok_or_else(|| bad(CMD, "`rotation` doit être un angle en degrés"))?.to_radians(),
    };
    let centre = match p.get("centre") {
        None | Some(Value::Null) => centre_par_defaut(s)?,
        Some(_) => point_param(p, "centre").ok_or_else(|| bad(CMD, "`centre` doit être [x, y]"))?,
    };
    creer_planche(s, &o, centre, rotation)
}

/// Écrit `champs` dans la fiche et la répercute sur tous les cartouches.
fn run_planprojet(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "planprojet";
    let mut f = fiche(s);
    match p.get("champs") {
        None | Some(Value::Null) => {}
        Some(Value::Object(m)) => {
            for (k, v) in m {
                let tag = k.to_ascii_uppercase();
                if !CHAMPS_FICHE.contains(&tag.as_str()) {
                    return Err(bad(CMD, format!("champ inconnu : {k} (champs : {})", CHAMPS_FICHE.join(", "))));
                }
                let v = match v {
                    Value::String(t) => t.clone(),
                    Value::Null => String::new(),
                    autre => autre.to_string(),
                };
                f.insert(tag, v);
            }
            ecrire_fiche(s, &f)?;
        }
        Some(v) => return Err(bad(CMD, format!("`champs` doit être un objet {{CHAMP: valeur}}, reçu {v}"))),
    }
    let mut n = 0;
    if p.get("champs").is_some_and(Value::is_object) {
        for (_, h) in cartouches(s) {
            if majer_attributs(s, h, &f)? {
                n += 1;
            }
        }
    }
    Ok(json!({ "fiche": f, "cartouches": n }))
}

/// Lance `r` ; une erreur de paramètres est affichée au lieu d'interrompre la session.
fn afficher(s: &mut Session, r: Result<Value>) -> Result<()> {
    match r {
        Ok(_) => Ok(()),
        Err(EngineError::BadParams { msg, .. }) => {
            s.echo(msg);
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// PLANPROJET au clavier : un champ après l'autre, Entrée garde la valeur actuelle.
struct PlanProjetM {
    fiche: BTreeMap<String, String>,
    i: usize,
}

impl Interactive for PlanProjetM {
    fn name(&self) -> &'static str {
        "PLANPROJET"
    }
    fn prompt(&self, _: &Session) -> Prompt {
        let champ = CHAMPS_FICHE.get(self.i).copied().unwrap_or("");
        let actuel = self.fiche.get(champ).cloned().unwrap_or_default();
        Prompt::new(libelle(champ), Accept::TEXT).default(actuel)
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Cancel => return Ok(Step::Cancel),
            Input::Text(t) if !t.trim().is_empty() => {
                if let Some(champ) = CHAMPS_FICHE.get(self.i) {
                    self.fiche.insert(champ.to_string(), t.trim().to_string());
                }
            }
            Input::Text(_) | Input::Enter => {}
            _ => return Ok(Step::Continue),
        }
        self.i += 1;
        if self.i < CHAMPS_FICHE.len() {
            return Ok(Step::Continue);
        }
        let r = run_planprojet(s, &json!({ "champs": self.fiche }));
        afficher(s, r)?;
        Ok(Step::Done)
    }
}
