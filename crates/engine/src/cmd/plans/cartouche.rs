//! Le cartouche générique, la fiche projet et la mise à jour des cartouches.

use std::collections::BTreeMap;
use std::sync::Arc;

use cadcraft_doc::{Attrib, Block, Entity, EntityKind, HAlign, Handle, LwPolyline, Space, Text, VAlign, Wipeout};
use cadcraft_geom::{PolyVertex, Vec2, Vec3};

use crate::{Result, Session};

/// Les champs communs à tout le projet (fiche projet), dans l'ordre où on les demande.
pub(crate) const CHAMPS_FICHE: [&str; 8] = ["MAITRE_OUVRAGE", "COMMUNE", "OPERATION", "DOSSIER", "DESSINATEUR", "PHASE", "SYSTEME", "ALTIMETRIE"];
pub(crate) const BLOC_CARTOUCHE: &str = "CARTOUCHE_GENERIQUE";
pub(crate) const BLOC_FICHE: &str = "FICHE_PROJET";
/// Taille du cartouche générique (mm) ; son point de base est son coin bas-droit.
pub(crate) const LARGEUR_CARTOUCHE: f64 = 180.0;
pub(crate) const HAUTEUR_CARTOUCHE: f64 = 62.0;

/// Le libellé affiché au-dessus d'un champ.
pub(crate) fn libelle(champ: &str) -> &'static str {
    match champ {
        "MAITRE_OUVRAGE" => "Maître d'ouvrage",
        "COMMUNE" => "Commune",
        "OPERATION" => "Opération",
        "DOSSIER" => "N° de dossier",
        "DESSINATEUR" => "Dessinateur",
        "PHASE" => "Phase",
        "SYSTEME" => "Système de coordonnées",
        "ALTIMETRIE" => "Altimétrie",
        "TITRE" => "Titre",
        "ECHELLE" => "Échelle",
        "FORMAT" => "Format",
        "PLANCHE" => "Planche",
        "DATE" => "Date",
        "INDICE" => "Indice",
        _ => "",
    }
}

fn valeur_par_defaut(champ: &str) -> &'static str {
    match champ {
        "SYSTEME" => "RGF93 / Lambert 93",
        "ALTIMETRIE" => "NGF-IGN69",
        _ => "",
    }
}

/// La fiche projet : le bloc FICHE_PROJET, sinon les valeurs d'un cartouche existant (fiche
/// purgée), sinon les valeurs par défaut.
pub(crate) fn fiche(s: &Session) -> BTreeMap<String, String> {
    let mut f: BTreeMap<String, String> = CHAMPS_FICHE.iter().map(|c| (c.to_string(), valeur_par_defaut(c).to_string())).collect();
    let Ok(d) = s.doc() else { return f };
    if let Some(b) = d.block(BLOC_FICHE) {
        for e in b.entities.iter() {
            if let EntityKind::AttDef(a) = &e.kind
                && let Some(v) = f.get_mut(&a.tag)
            {
                *v = a.text.value.clone();
            }
        }
        return f;
    }
    if let Some((_, h)) = cartouches(s).first()
        && let Some(EntityKind::Insert(i)) = d.entity(*h).map(|e| &e.kind)
    {
        for a in &i.attribs {
            if let Some(v) = f.get_mut(&a.tag) {
                *v = a.text.value.clone();
            }
        }
    }
    f
}

/// Enregistre la fiche dans le bloc FICHE_PROJET (des définitions d'attributs, sans dessin).
pub(crate) fn ecrire_fiche(s: &mut Session, f: &BTreeMap<String, String>) -> Result<()> {
    let d = s.doc_mut()?;
    let mut b = Block::new(BLOC_FICHE);
    b.description = "Fiche projet (valeurs des cartouches)".into();
    for (i, champ) in CHAMPS_FICHE.iter().enumerate() {
        let valeur = f.get(*champ).cloned().unwrap_or_default();
        let h = d.new_handle();
        let def = attdef(champ, &valeur, Vec2::new(0.0, -(i as f64) * 3.0), 2.0, HAlign::Left, true);
        b.entities.push(Entity::new(h, def));
    }
    d.blocks.insert(BLOC_FICHE.into(), Arc::new(b));
    s.touch();
    Ok(())
}

/// Les cartouches du dessin (références de bloc qui ont un attribut PLANCHE), présentation par
/// présentation dans l'ordre des onglets.
pub(crate) fn cartouches(s: &Session) -> Vec<(Space, Handle)> {
    let Ok(d) = s.doc() else { return Vec::new() };
    let mut layouts: Vec<_> = d.layouts.iter().collect();
    layouts.sort_by_key(|l| l.tab_order);
    layouts
        .into_iter()
        .flat_map(|l| {
            l.entities.iter().filter_map(move |e| match &e.kind {
                EntityKind::Insert(i) if i.attribs.iter().any(|a| a.tag == "PLANCHE") => Some((Space::Paper(l.name.clone()), e.handle)),
                _ => None,
            })
        })
        .collect()
}

/// Écrit dans la référence `h` les valeurs dont l'étiquette existe ; dit si quelque chose a changé.
pub(crate) fn majer_attributs(s: &mut Session, h: Handle, valeurs: &BTreeMap<String, String>) -> Result<bool> {
    let mut change = false;
    s.doc_mut()?.modify_entity(h, |e| {
        if let EntityKind::Insert(i) = &mut e.kind {
            for a in &mut i.attribs {
                if let Some(v) = valeurs.get(&a.tag)
                    && a.text.value != *v
                {
                    a.text.value = v.clone();
                    change = true;
                }
            }
        }
    })?;
    if change {
        s.touch();
    }
    Ok(change)
}

/// Les valeurs d'une référence de cartouche.
pub(crate) fn attributs(s: &Session, h: Handle) -> BTreeMap<String, String> {
    match s.doc().ok().and_then(|d| d.entity(h)).map(|e| &e.kind) {
        Some(EntityKind::Insert(i)) => i.attribs.iter().map(|a| (a.tag.clone(), a.text.value.clone())).collect(),
        _ => BTreeMap::new(),
    }
}

fn texte(at: Vec2, hauteur: f64, valeur: &str, h: HAlign, v: VAlign) -> Text {
    let insert = Vec3::new(at.x, at.y, 0.0);
    let gauche = h == HAlign::Left && v == VAlign::Baseline;
    Text {
        insert,
        align_pt: if gauche { None } else { Some(insert) },
        height: hauteur,
        value: valeur.to_string(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: "Standard".into(),
        halign: h,
        valign: v,
        backwards: false,
        upside_down: false,
    }
}

fn attdef(tag: &str, valeur: &str, at: Vec2, hauteur: f64, h: HAlign, invisible: bool) -> EntityKind {
    let v = if h == HAlign::Left { VAlign::Baseline } else { VAlign::Middle };
    EntityKind::AttDef(Attrib {
        tag: tag.to_string(),
        text: texte(at, hauteur, valeur, h, v),
        invisible,
        constant: false,
        prompt: libelle(tag).to_string(),
        props: Default::default(),
        multiline: None,
        modes: Default::default(),
    })
}

fn polyligne(pts: &[Vec2], fermee: bool) -> EntityKind {
    EntityKind::LwPolyline(LwPolyline {
        vertices: pts.iter().map(|p| PolyVertex::new(*p)).collect(),
        closed: fermee,
        const_width: 0.0,
        elevation: 0.0,
        plinegen: false,
    })
}

/// Les cases du cartouche générique : (champ, x gauche, x droit, y bas, y haut), en mm depuis le
/// coin bas-droit.
const CASES: [(&str, f64, f64, f64, f64); 15] = [
    ("TITRE", -180.0, 0.0, 48.0, 62.0),
    ("MAITRE_OUVRAGE", -180.0, -90.0, 38.0, 48.0),
    ("COMMUNE", -90.0, 0.0, 38.0, 48.0),
    ("OPERATION", -180.0, -90.0, 28.0, 38.0),
    ("DOSSIER", -90.0, -45.0, 28.0, 38.0),
    ("DESSINATEUR", -45.0, 0.0, 28.0, 38.0),
    ("ECHELLE", -180.0, -135.0, 20.0, 28.0),
    ("FORMAT", -135.0, -90.0, 20.0, 28.0),
    ("PLANCHE", -90.0, -45.0, 20.0, 28.0),
    ("DATE", -45.0, 0.0, 20.0, 28.0),
    ("SYSTEME", -180.0, -90.0, 12.0, 20.0),
    ("ALTIMETRIE", -90.0, -45.0, 12.0, 20.0),
    ("PHASE", -45.0, -20.0, 12.0, 20.0),
    ("INDICE", -20.0, 0.0, 12.0, 20.0),
    ("REV", -180.0, 0.0, 0.0, 12.0),
];

/// Définit le bloc CARTOUCHE_GENERIQUE s'il n'existe pas encore.
pub(crate) fn definir_cartouche_generique(s: &mut Session) -> Result<()> {
    let d = s.doc_mut()?;
    if d.block(BLOC_CARTOUCHE).is_some() {
        return Ok(());
    }
    let (l, h) = (LARGEUR_CARTOUCHE, HAUTEUR_CARTOUCHE);
    let mut objets: Vec<EntityKind> = Vec::new();
    let contour = [Vec2::new(-l, 0.0), Vec2::new(0.0, 0.0), Vec2::new(0.0, h), Vec2::new(-l, h)];
    // Le masque cache ce que la fenêtre montre sous le cartouche.
    objets.push(EntityKind::Wipeout(Wipeout { boundary: contour.to_vec() }));
    objets.push(polyligne(&contour, true));
    for (champ, x0, x1, y0, y1) in CASES {
        objets.push(polyligne(&[Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)], true));
        match champ {
            "REV" => {
                for (i, tag) in ["REV1", "REV2", "REV3"].iter().enumerate() {
                    objets.push(attdef(tag, "", Vec2::new(x0 + 2.0, y1 - 3.3 - i as f64 * 3.8), 2.2, HAlign::Left, false));
                }
            }
            "TITRE" => {
                objets.push(EntityKind::Text(texte(Vec2::new(x0 + 1.5, y1 - 2.6), 1.8, libelle(champ), HAlign::Left, VAlign::Baseline)));
                objets.push(attdef(champ, "", Vec2::new((x0 + x1) / 2.0, (y0 + y1) / 2.0 - 1.0), 4.5, HAlign::Center, false));
            }
            _ => {
                objets.push(EntityKind::Text(texte(Vec2::new(x0 + 1.5, y1 - 2.6), 1.8, libelle(champ), HAlign::Left, VAlign::Baseline)));
                objets.push(attdef(champ, "", Vec2::new(x0 + 1.5, y0 + 1.8), 2.5, HAlign::Left, false));
            }
        }
    }
    let mut b = Block::new(BLOC_CARTOUCHE);
    b.description = "Cartouche générique 180 × 62 mm".into();
    for k in objets {
        let h = d.new_handle();
        b.entities.push(Entity::new(h, k));
    }
    d.blocks.insert(BLOC_CARTOUCHE.into(), Arc::new(b));
    Ok(())
}
