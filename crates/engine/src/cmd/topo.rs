//! Fonctions topographiques : import de semis de points (TOPOIMPORT), MNT par triangulation,
//! courbes de niveau et altitude sur le MNT.

use std::collections::HashMap;

use cadcraft_doc::{EntityKind, HAlign, Point, Text, VAlign};
use cadcraft_geom::Vec3;
use cadcraft_geom::topo::{PointTopo, lire_semis};
use serde_json::{Value, json};

use super::{CommandSpec, bad, bool_or, size_param, str_param};
use crate::{Result, Session};

/// Deux points plus proches que ça en XY (1 mm) sont des doublons : on garde le premier.
pub(crate) const TOL_DOUBLON: f64 = 0.001;
/// Taille maximale d'un fichier de semis lu depuis le disque.
#[cfg(not(target_arch = "wasm32"))]
const MAX_SEMIS_BYTES: usize = 256 << 20;
const HAUTEUR_TEXTE: f64 = 0.5;

pub const CALQUE_POINTS: &str = "TOPO_POINTS";
pub const CALQUE_MAT: &str = "TOPO_MAT";
pub const CALQUE_ALT: &str = "TOPO_ALT";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("topoimport", "Importer un semis de points", run_topoimport)
            .menu(&["Topo", "Importer un semis de points"])
            .params(
                "{path? | text?, ordre?: MXYZC|MXYZ|XYZ|XYZC (défaut MXYZC), hauteurTexte? (défaut 0.5), etiquettes?: bool (défaut true)} → {lues, importees, ignorees: [{ligne, raison}], calques}",
            ),
    ]
}

fn texte_source(cmd: &str, p: &Value) -> Result<String> {
    if let Some(_path) = str_param(p, "path") {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = _path;
            crate::file_access::check_read(path).map_err(|e| bad(cmd, e))?;
            let bytes = crate::capped_read::read_capped(std::path::Path::new(path), MAX_SEMIS_BYTES).map_err(|e| bad(cmd, format!("{path} : {e}")))?;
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
