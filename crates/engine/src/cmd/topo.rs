//! Fonctions topographiques : import de semis de points (TOPOIMPORT), MNT par triangulation,
//! courbes de niveau et altitude sur le MNT.

use std::collections::HashMap;

use cadcraft_doc::{EntityKind, HAlign, Handle, LwPolyline, Point, PolyfaceMesh, Text, VAlign};
use cadcraft_geom::topo::{PointTopo, Tin, courbes_de_niveau, lire_semis, trianguler};
use cadcraft_geom::{PolyVertex, Vec2, Vec3};
use serde_json::{Value, json};

use super::{CommandSpec, bad, bool_or, point_req, size_param, str_param, targets};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

/// Deux points plus proches que ça en XY (1 mm) sont des doublons : on garde le premier.
pub(crate) const TOL_DOUBLON: f64 = 0.001;
/// Taille maximale d'un fichier de semis lu depuis le disque.
#[cfg(not(target_arch = "wasm32"))]
const MAX_SEMIS_BYTES: usize = 256 << 20;
const HAUTEUR_TEXTE: f64 = 0.5;

pub const CALQUE_POINTS: &str = "TOPO_POINTS";
pub const CALQUE_MAT: &str = "TOPO_MAT";
pub const CALQUE_ALT: &str = "TOPO_ALT";
pub const CALQUE_MNT: &str = "MNT";
pub const CALQUE_NORMALES: &str = "COURBES_NORMALES";
pub const CALQUE_MAITRESSES: &str = "COURBES_MAITRESSES";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("topoimport", "Import Survey Points", run_topoimport)
            .menu(&["Tools", "Survey", "Import Survey Points"])
            .params(
                "{path? | text?, ordre?: MXYZC|MXYZ|XYZ|XYZC (défaut MXYZC), hauteurTexte? (défaut 0.5), etiquettes?: bool (défaut true)} → {lues, importees, ignorees: [{ligne, raison}], calques}",
            )
            .interactive(|_| Ok(Box::new(TopoImportM))),
        CommandSpec::new("mnt", "Create Terrain Model", run_mnt)
            .menu(&["Tools", "Survey", "Create Terrain Model"])
            .params(
                "{handles? (défaut : la sélection, sinon tous les points de l'espace courant), ruptures?: [handles de polylignes 3D], areteMax?: longueur maximale d'arête} → {handle, sommets, triangles}",
            ),
        CommandSpec::new("courbes", "Contour Lines", run_courbes)
            .menu(&["Tools", "Survey", "Contour Lines"])
            .params(
                "{handle? (MNT ; défaut : le maillage sélectionné, sinon le dernier du calque MNT), equidistance (> 0), maitresse?: une courbe sur N (défaut 5), cotes?: bool (défaut true), hauteurTexte? (défaut 0.5)} → {normales, maitresses}",
            )
            .interactive(|_| Ok(Box::new(CourbesM::default()))),
        CommandSpec::new("altimnt", "Elevation on Terrain Model", run_altimnt)
            .menu(&["Tools", "Survey", "Elevation on Terrain Model"])
            .params("{at: [x, y], handle? (MNT, défaut comme COURBES), etiquette?: bool (défaut false), hauteurTexte? (défaut 0.5)} → {z}")
            .interactive(|_| Ok(Box::new(AltiMntM))),
    ]
}

fn texte_source(cmd: &str, p: &Value) -> Result<String> {
    if let Some(_path) = str_param(p, "path") {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = _path;
            crate::file_access::check_read(path).map_err(|e| bad(cmd, e))?;
            let bytes =
                crate::capped_read::read_capped(std::path::Path::new(path), MAX_SEMIS_BYTES).map_err(|e| bad(cmd, format!("{path} : {e}")))?;
            return Ok(String::from_utf8_lossy(&bytes).into_owned());
        }
        #[cfg(target_arch = "wasm32")]
        return Err(bad(cmd, "les chemins ne sont pas disponibles sur le web ; passer `text`"));
    }
    str_param(p, "text").map(str::to_string).ok_or_else(|| bad(cmd, "`path` ou `text` est requis"))
}

/// Le calque d'un point selon son code.
fn calque_du_code(code: &str) -> String {
    let c = code.trim();
    if c.is_empty() { CALQUE_POINTS.to_string() } else { format!("TOPO_{}", c.to_uppercase()) }
}

/// Une étiquette texte posée à droite du point.
pub(crate) fn etiquette(at: Vec3, decalage_y: f64, hauteur: f64, valeur: String) -> EntityKind {
    let insert = Vec3::new(at.x + hauteur * 0.5, at.y + decalage_y, at.z);
    EntityKind::Text(Text {
        insert,
        align_pt: None,
        height: hauteur,
        value: valeur,
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: "Standard".to_string(),
        halign: HAlign::default(),
        valign: VAlign::default(),
        backwards: false,
        upside_down: false,
    })
}

/// Clé de doublon : XY au millimètre.
fn cle_xy(p: Vec3) -> (i64, i64) {
    ((p.x / TOL_DOUBLON).round() as i64, (p.y / TOL_DOUBLON).round() as i64)
}

fn run_topoimport(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "topoimport";
    let texte = texte_source(CMD, p)?;
    let ordre = str_param(p, "ordre").unwrap_or("MXYZC");
    let hauteur = size_param(CMD, p, "hauteurTexte", false)?.unwrap_or(HAUTEUR_TEXTE);
    let etiquettes = bool_or(p, "etiquettes", true);
    let semis = lire_semis(&texte, ordre);
    let mut ignorees = semis.ignorees.clone();

    // PHASE 1 : écarter les doublons XY (on garde le premier), en conservant le n° de ligne.
    let numeros = numeros_de_ligne(&texte, &semis.ignorees);
    let mut vus: HashMap<(i64, i64), Vec<(Vec3, String)>> = HashMap::new();
    let mut retenus: Vec<&PointTopo> = Vec::with_capacity(semis.points.len());
    for (pt, ligne) in semis.points.iter().zip(numeros) {
        let cle = cle_xy(pt.p);
        // Les cases voisines couvrent les points à moins d'1 mm de part et d'autre d'une limite.
        let premier = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (cle.0 + dx, cle.1 + dy)))
            .filter_map(|k| vus.get(&k))
            .flatten()
            .find(|(q, _)| q.xy().dist(pt.p.xy()) < TOL_DOUBLON)
            .map(|(_, m)| m.clone());
        if let Some(premier) = premier {
            ignorees.push((ligne, format!("doublon du point {premier}")));
            continue;
        }
        vus.entry(cle).or_default().push((pt.p, pt.matricule.clone()));
        retenus.push(pt);
    }
    if retenus.is_empty() {
        return Err(bad(CMD, "aucun point valide dans le semis"));
    }

    // PHASE 2 : créer les points et leurs étiquettes.
    let mut calques: Vec<String> = Vec::new();
    for pt in &retenus {
        let calque = calque_du_code(&pt.code);
        s.add_entity_on(EntityKind::Point(Point { p: pt.p, angle: 0.0 }), Some(&calque))?;
        if !calques.contains(&calque) {
            calques.push(calque);
        }
        if etiquettes {
            if !pt.matricule.is_empty() {
                s.add_entity_on(etiquette(pt.p, 0.2 * hauteur, hauteur, pt.matricule.clone()), Some(CALQUE_MAT))?;
            }
            s.add_entity_on(etiquette(pt.p, -1.2 * hauteur, hauteur, format!("{:.2}", pt.p.z)), Some(CALQUE_ALT))?;
        }
    }
    ignorees.sort_by_key(|(l, _)| *l);
    let lues = retenus.len() + ignorees.len();
    s.echo(format!("Semis : {lues} lignes lues, {} points importés, {} ignorées.", retenus.len(), ignorees.len()));
    Ok(json!({
        "lues": lues,
        "importees": retenus.len(),
        "ignorees": ignorees.iter().map(|(l, r)| json!({ "ligne": l, "raison": r })).collect::<Vec<_>>(),
        "calques": calques,
    }))
}

/// Les n° de ligne (1-based) des points lus, dans l'ordre : les lignes non vides moins les écartées.
fn numeros_de_ligne(texte: &str, ignorees: &[(usize, String)]) -> Vec<usize> {
    texte
        .lines()
        .enumerate()
        .filter(|(i, l)| !l.trim().trim_start_matches('\u{feff}').is_empty() && !ignorees.iter().any(|(n, _)| *n == i + 1))
        .map(|(i, _)| i + 1)
        .collect()
}

/// Les handles d'une liste JSON (`ruptures`).
fn handles_de(cmd: &str, p: &Value, cle: &str) -> Result<Vec<Handle>> {
    match p.get(cle) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| {
                v.as_str()
                    .and_then(Handle::parse_hex)
                    .or_else(|| v.as_u64().map(Handle))
                    .ok_or_else(|| bad(cmd, format!("`{cle}` : {v} n'est pas un handle")))
            })
            .collect(),
        Some(v) => Err(bad(cmd, format!("`{cle}` doit être une liste de handles, reçu {v}"))),
    }
}

fn run_mnt(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "mnt";
    // PHASE 1 : les points (sélection, sinon tous les points de l'espace courant).
    let choisis = targets(s, p)?;
    let doc = s.doc()?;
    let points: Vec<Vec3> = if choisis.is_empty() {
        doc.space(&s.space())
            .map(|st| st.iter().filter_map(|e| if let EntityKind::Point(pt) = &e.kind { Some(pt.p) } else { None }).collect())
            .unwrap_or_default()
    } else {
        choisis.iter().filter_map(|h| doc.entity(*h)).filter_map(|e| if let EntityKind::Point(pt) = &e.kind { Some(pt.p) } else { None }).collect()
    };
    // PHASE 2 : les lignes de rupture.
    let mut ruptures: Vec<Vec<Vec3>> = Vec::new();
    for h in handles_de(CMD, p, "ruptures")? {
        match doc.entity(h).map(|e| &e.kind) {
            Some(EntityKind::Polyline3d(pl)) => {
                let mut pts = pl.points.clone();
                if pl.closed
                    && let Some(premier) = pts.first().copied()
                {
                    pts.push(premier);
                }
                ruptures.push(pts);
            }
            Some(_) => return Err(bad(CMD, format!("la rupture {} n'est pas une polyligne 3D", h.hex()))),
            None => return Err(bad(CMD, format!("rupture {} introuvable", h.hex()))),
        }
    }
    let arete_max = size_param(CMD, p, "areteMax", false)?;
    // PHASE 3 : triangulation et maillage.
    let tin = trianguler(&points, &ruptures, arete_max).map_err(|e| bad(CMD, e))?;
    let (sommets, triangles) = (tin.sommets.len(), tin.triangles.len());
    let h = s.add_entity_on(EntityKind::PolyfaceMesh(polyface_de(&tin)), Some(CALQUE_MNT))?;
    s.echo(format!("MNT : {} points, {sommets} sommets, {triangles} triangles.", points.len()));
    Ok(json!({ "handle": h.hex(), "sommets": sommets, "triangles": triangles }))
}

/// Un MNT en maillage polyface (indices 1-based, 4e indice 0 pour un triangle).
pub(crate) fn polyface_de(tin: &Tin) -> PolyfaceMesh {
    PolyfaceMesh {
        vertices: tin.sommets.clone(),
        faces: tin.triangles.iter().map(|t| [t[0] as i32 + 1, t[1] as i32 + 1, t[2] as i32 + 1, 0]).collect(),
    }
}

/// Le MNT à utiliser : `handle`, sinon le maillage polyface sélectionné, sinon le dernier
/// maillage du calque MNT de l'espace courant.
pub(crate) fn mnt_choisi(s: &Session, cmd: &str, p: &Value) -> Result<Tin> {
    let doc = s.doc()?;
    let maillage = |h: Handle| match doc.entity(h).map(|e| &e.kind) {
        Some(EntityKind::PolyfaceMesh(m)) => Some(m.clone()),
        _ => None,
    };
    let m = match p.get("handle") {
        Some(v) if !v.is_null() => {
            let h = v
                .as_str()
                .and_then(Handle::parse_hex)
                .or_else(|| v.as_u64().map(Handle))
                .ok_or_else(|| bad(cmd, format!("`handle` : {v} n'est pas un handle")))?;
            Some(maillage(h).ok_or_else(|| bad(cmd, format!("{} n'est pas un maillage polyface", h.hex())))?)
        }
        _ => s.selection().into_iter().find_map(maillage).or_else(|| {
            doc.space(&s.space()).and_then(|st| {
                st.iter_rev().find_map(|e| match &e.kind {
                    EntityKind::PolyfaceMesh(m) if e.common.layer.eq_ignore_ascii_case(CALQUE_MNT) => Some(m.clone()),
                    _ => None,
                })
            })
        }),
    };
    let m = m.ok_or_else(|| bad(cmd, "aucun MNT : lancer d'abord MNT, ou sélectionner un maillage"))?;
    let tin = tin_depuis_polyface(&m);
    if tin.triangles.is_empty() {
        return Err(bad(cmd, "le maillage n'a aucune face"));
    }
    Ok(tin)
}

/// Un maillage polyface en MNT : faces à 3 sommets, ou 4 coupées en deux triangles.
pub(crate) fn tin_depuis_polyface(m: &PolyfaceMesh) -> Tin {
    let n = m.vertices.len() as u32;
    let mut triangles = Vec::with_capacity(m.faces.len());
    for f in &m.faces {
        let idx: Vec<u32> = f.iter().take_while(|&&i| i != 0).map(|i| i.unsigned_abs() - 1).collect();
        if idx.iter().any(|&i| i >= n) {
            continue;
        }
        match idx[..] {
            [a, b, c] => triangles.push([a, b, c]),
            [a, b, c, d] => {
                triangles.push([a, b, c]);
                triangles.push([a, c, d]);
            }
            _ => {}
        }
    }
    Tin { sommets: m.vertices.clone(), triangles }
}

/// Une cote d'altitude : entière sans décimale, sinon à 2 décimales.
fn texte_cote(z: f64) -> String {
    if (z - z.round()).abs() < 1e-9 { format!("{:.0}", z.round()) } else { format!("{z:.2}") }
}

fn run_courbes(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "courbes";
    let equidistance = size_param(CMD, p, "equidistance", false)?.ok_or_else(|| bad(CMD, "`equidistance` (nombre > 0) est requise"))?;
    let maitresse = match p.get("maitresse") {
        None | Some(Value::Null) => 5,
        Some(v) => v.as_u64().filter(|m| *m >= 1).ok_or_else(|| bad(CMD, "`maitresse` doit être un entier ≥ 1"))? as i64,
    };
    let cotes = bool_or(p, "cotes", true);
    let hauteur = size_param(CMD, p, "hauteurTexte", false)?.unwrap_or(HAUTEUR_TEXTE);
    let tin = mnt_choisi(s, CMD, p)?;

    // PHASE 1 : calcul des courbes.
    let courbes = courbes_de_niveau(&tin, equidistance);
    // PHASE 2 : création des polylignes (et des cotes sur les maîtresses).
    let (mut normales, mut maitresses) = (0usize, 0usize);
    for c in &courbes {
        let k = (c.z / equidistance).round() as i64;
        let est_maitresse = k.rem_euclid(maitresse) == 0;
        let calque = if est_maitresse { CALQUE_MAITRESSES } else { CALQUE_NORMALES };
        let pl = LwPolyline {
            vertices: c.points.iter().map(|q| PolyVertex::new(*q)).collect(),
            closed: c.fermee,
            const_width: 0.0,
            elevation: c.z,
            plinegen: false,
        };
        s.add_entity_on(EntityKind::LwPolyline(pl), Some(calque))?;
        if est_maitresse {
            maitresses += 1;
            if cotes && let Some(t) = cote_de_courbe(&c.points, c.z, hauteur) {
                s.add_entity_on(t, Some(CALQUE_MAITRESSES))?;
            }
        } else {
            normales += 1;
        }
    }
    s.echo(format!("Courbes : {normales} normales, {maitresses} maîtresses (équidistance {equidistance})."));
    Ok(json!({ "normales": normales, "maitresses": maitresses }))
}

/// La cote d'une courbe : au milieu de la polyligne, orientée selon elle et lisible.
fn cote_de_courbe(points: &[Vec2], z: f64, hauteur: f64) -> Option<EntityKind> {
    let i = points.len() / 2;
    let a = *points.get(i.saturating_sub(1))?;
    let b = *points.get(i)?;
    let mut angle = (b.y - a.y).atan2(b.x - a.x);
    if angle > std::f64::consts::FRAC_PI_2 || angle <= -std::f64::consts::FRAC_PI_2 {
        angle += std::f64::consts::PI;
    }
    let milieu = Vec2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let mut t = etiquette(Vec3::new(milieu.x, milieu.y, z), 0.0, hauteur, texte_cote(z));
    if let EntityKind::Text(txt) = &mut t {
        txt.insert = Vec3::new(milieu.x, milieu.y, z);
        txt.align_pt = Some(txt.insert);
        txt.halign = HAlign::Center;
        txt.valign = VAlign::Middle;
        txt.rotation = angle;
    }
    Some(t)
}

fn run_altimnt(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "altimnt";
    let at = point_req(CMD, p, "at")?;
    let hauteur = size_param(CMD, p, "hauteurTexte", false)?.unwrap_or(HAUTEUR_TEXTE);
    let tin = mnt_choisi(s, CMD, p)?;
    let z = tin.altitude(at.x, at.y).ok_or_else(|| bad(CMD, format!("le point ({:.3}, {:.3}) est hors du MNT", at.x, at.y)))?;
    if bool_or(p, "etiquette", false) {
        s.add_entity_on(etiquette(Vec3::new(at.x, at.y, z), 0.0, hauteur, format!("{z:.2}")), Some(CALQUE_ALT))?;
    }
    s.echo(format!("Z = {z:.3}"));
    Ok(json!({ "z": z }))
}

// ---------- invites (menu et ligne de commande) ----------

/// Lance `run` ; une erreur de paramètres est affichée au lieu d'interrompre la session.
fn executer_et_afficher(s: &mut Session, r: Result<Value>) -> Result<()> {
    match r {
        Ok(_) => Ok(()),
        Err(EngineError::BadParams { msg, .. }) => {
            s.echo(msg);
            Ok(())
        }
        Err(e) => Err(e),
    }
}

struct TopoImportM;

impl Interactive for TopoImportM {
    fn name(&self) -> &'static str {
        "TOPOIMPORT"
    }
    fn prompt(&self, _: &Session) -> Prompt {
        Prompt::new("Fichier du semis de points (matricule X Y Z code)", Accept::TEXT)
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let Input::Text(t) = i else { return Ok(if matches!(i, Input::Cancel | Input::Enter) { Step::Cancel } else { Step::Continue }) };
        let chemin = t.trim().trim_matches('"');
        if chemin.is_empty() {
            return Ok(Step::Cancel);
        }
        let r = run_topoimport(s, &json!({ "path": chemin }));
        executer_et_afficher(s, r)?;
        Ok(Step::Done)
    }
}

#[derive(Default)]
struct CourbesM {
    equidistance: Option<f64>,
}

impl Interactive for CourbesM {
    fn name(&self) -> &'static str {
        "COURBES"
    }
    fn prompt(&self, _: &Session) -> Prompt {
        match self.equidistance {
            None => Prompt::new("Équidistance des courbes", Accept::NUMBER).default("1"),
            Some(_) => Prompt::new("Une courbe maîtresse toutes les N courbes", Accept::NUMBER).default("5"),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let texte = match i {
            Input::Cancel => return Ok(Step::Cancel),
            Input::Enter => String::new(),
            Input::Text(t) => t,
            _ => return Ok(Step::Continue),
        };
        let Some(e) = self.equidistance else {
            let e = if texte.trim().is_empty() { Some(1.0) } else { super::machines::number(texte.trim()) };
            match e.filter(|e| e.is_finite() && *e > 0.0) {
                Some(e) => self.equidistance = Some(e),
                None => s.echo("L'équidistance doit être un nombre positif."),
            }
            return Ok(Step::Continue);
        };
        let m = if texte.trim().is_empty() { Some(5) } else { texte.trim().parse::<u64>().ok().filter(|m| *m >= 1) };
        let Some(m) = m else {
            s.echo("Il faut un entier ≥ 1.");
            return Ok(Step::Continue);
        };
        let r = run_courbes(s, &json!({ "equidistance": e, "maitresse": m }));
        executer_et_afficher(s, r)?;
        Ok(Step::Done)
    }
}

struct AltiMntM;

impl Interactive for AltiMntM {
    fn name(&self) -> &'static str {
        "ALTIMNT"
    }
    fn prompt(&self, _: &Session) -> Prompt {
        Prompt::new("Point où lire l'altitude (Entrée pour finir)", Accept::POINT)
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Point(p) => {
                let r = run_altimnt(s, &json!({ "at": [p.x, p.y] }));
                executer_et_afficher(s, r)?;
                Ok(Step::Continue)
            }
            Input::Enter | Input::Cancel => Ok(Step::Done),
            _ => Ok(Step::Continue),
        }
    }
}
