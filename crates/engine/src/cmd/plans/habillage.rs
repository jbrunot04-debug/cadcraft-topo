//! L'habillage d'une planche : flèche du nord, échelle graphique, carroyage.

use std::sync::Arc;

use cadcraft_doc::{Block, Entity, EntityKind, HAlign, Insert, Line, LwPolyline, Solid, Space, VAlign, Viewport, Wipeout};
use cadcraft_geom::topo::plan::{pas_rond, segment_dans_rect};
use cadcraft_geom::{Bounds2, PolyVertex, Vec2, Vec3};

use super::{CALQUE_HABILLAGE, OptionsPlan, ajouter, texte};
use crate::{Result, Session};

pub(crate) const CALQUE_CARROYAGE: &str = "PLAN_CARROYAGE";
const BLOC_NORD: &str = "NORD_GENERIQUE";
/// Écart minimal entre deux lignes du carroyage sur le papier (mm).
const PAS_CARROYAGE_MIN: f64 = 40.0;
/// Longueur minimale de l'échelle graphique sur le papier (mm).
const BARRE_MIN: f64 = 50.0;
const DEMI_CROIX: f64 = 2.5;
const HAUTEUR_COTE: f64 = 2.0;

fn v3(p: Vec2) -> Vec3 {
    Vec3::new(p.x, p.y, 0.0)
}

fn solide(a: Vec2, b: Vec2) -> EntityKind {
    // Ordre DXF : bas-gauche, bas-droit, haut-gauche, haut-droit.
    EntityKind::Solid(Solid { corners: [v3(a), v3(Vec2::new(b.x, a.y)), v3(Vec2::new(a.x, b.y)), v3(b)] })
}

fn contour(a: Vec2, b: Vec2) -> EntityKind {
    let pts = [a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)];
    EntityKind::LwPolyline(LwPolyline {
        vertices: pts.iter().map(|p| PolyVertex::new(*p)).collect(),
        closed: true,
        const_width: 0.0,
        elevation: 0.0,
        plinegen: false,
    })
}

fn definir_nord(s: &mut Session) -> Result<()> {
    let d = s.doc_mut()?;
    if d.block(BLOC_NORD).is_some() {
        return Ok(());
    }
    let mut b = Block::new(BLOC_NORD);
    b.description = "Flèche du nord".into();
    let pointe = Vec2::new(0.0, 8.0);
    let objets = [
        // Moitié gauche pleine, moitié droite au trait.
        EntityKind::Solid(Solid { corners: [v3(Vec2::new(-3.5, -6.0)), v3(Vec2::new(0.0, -3.0)), v3(pointe), v3(pointe)] }),
        EntityKind::LwPolyline(LwPolyline {
            vertices: [Vec2::new(-3.5, -6.0), Vec2::new(0.0, -3.0), Vec2::new(3.5, -6.0), pointe].iter().map(|p| PolyVertex::new(*p)).collect(),
            closed: true,
            const_width: 0.0,
            elevation: 0.0,
            plinegen: false,
        }),
        texte(Vec2::new(0.0, 10.0), 4.0, "N", 0.0, HAlign::Center, VAlign::Bottom),
    ];
    for k in objets {
        let h = d.new_handle();
        b.entities.push(Entity::new(h, k));
    }
    d.blocks.insert(BLOC_NORD.into(), Arc::new(b));
    Ok(())
}

/// Habille la présentation `nom` : `vp` est la fenêtre, `reserve` les zones à laisser libres
/// (le cartouche).
pub(crate) fn habiller(s: &mut Session, nom: &str, vp: &Viewport, reserve: &[Bounds2], o: &OptionsPlan) -> Result<()> {
    let papier = Space::Paper(nom.to_string());
    let f = o.facteur();
    let cadre = Bounds2::new(
        Vec2::new(vp.center.x - vp.width / 2.0, vp.center.y - vp.height / 2.0),
        Vec2::new(vp.center.x + vp.width / 2.0, vp.center.y + vp.height / 2.0),
    );
    let mut libres: Vec<Bounds2> = reserve.to_vec();

    // PHASE 1 : la flèche du nord, en haut à droite, tournée comme le nord de la vue.
    if o.nord {
        definir_nord(s)?;
        let at = Vec2::new(cadre.max.x - 12.0, cadre.max.y - 16.0);
        let ins = Insert { block: BLOC_NORD.into(), insert: v3(at), rotation: vp.twist, ..Insert::default() };
        ajouter(s, &papier, CALQUE_HABILLAGE, EntityKind::Insert(ins))?;
        libres.push(Bounds2::new(at - Vec2::new(10.0, 10.0), at + Vec2::new(10.0, 16.0)));
    }

    // PHASE 2 : l'échelle graphique, en bas à gauche : 4 cases alternées, « 0 » et la longueur.
    if o.barre {
        let longueur_m = pas_rond(BARRE_MIN / f);
        let longueur = longueur_m * f;
        // En bas à gauche ; au-dessus du cartouche quand la place manque à côté.
        let zone = |a: Vec2| Bounds2::new(a - Vec2::new(6.0, 7.0), a + Vec2::new(longueur + 12.0, 9.0));
        let mut a = Vec2::new(cadre.min.x + 8.0, cadre.min.y + 10.0);
        if let Some(r) = libres.iter().find(|r| chevauche(r, &zone(a))) {
            a.y = r.max.y + 10.0;
        }
        // Un fond masqué, pour lire l'échelle par-dessus le dessin.
        let fond = zone(a);
        let bord = vec![fond.min, Vec2::new(fond.max.x, fond.min.y), fond.max, Vec2::new(fond.min.x, fond.max.y)];
        ajouter(s, &papier, CALQUE_HABILLAGE, EntityKind::Wipeout(Wipeout { boundary: bord }))?;
        let case = longueur / 4.0;
        for i in 0..4 {
            let (p, q) = (a + Vec2::new(i as f64 * case, 0.0), a + Vec2::new((i + 1) as f64 * case, 2.0));
            let k = if i % 2 == 0 { solide(p, q) } else { contour(p, q) };
            ajouter(s, &papier, CALQUE_HABILLAGE, k)?;
        }
        ajouter(s, &papier, CALQUE_HABILLAGE, texte(a - Vec2::new(0.0, 1.5), 2.5, "0", 0.0, HAlign::Center, VAlign::Top))?;
        let valeur = format!("{} m", super::trim_nombre(longueur_m));
        ajouter(s, &papier, CALQUE_HABILLAGE, texte(a + Vec2::new(longueur, -1.5), 2.5, &valeur, 0.0, HAlign::Center, VAlign::Top))?;
        ajouter(
            s,
            &papier,
            CALQUE_HABILLAGE,
            texte(a + Vec2::new(0.0, 4.0), 3.0, &format!("Échelle {}", o.texte_echelle()), 0.0, HAlign::Left, VAlign::Baseline),
        )?;
        libres.push(zone(a));
    }

    // PHASE 3 : le carroyage : des croisillons aux nœuds, les coordonnées sur le bord haut et gauche.
    if o.carroyage {
        s.doc_mut()?.ensure_layer(CALQUE_CARROYAGE);
        carroyage(s, &papier, vp, cadre, &libres, f)?;
    }
    Ok(())
}

fn chevauche(a: &Bounds2, b: &Bounds2) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

fn carroyage(s: &mut Session, papier: &Space, vp: &Viewport, cadre: Bounds2, libres: &[Bounds2], f: f64) -> Result<()> {
    let pas = pas_rond(PAS_CARROYAGE_MIN / f);
    let decimales = if pas >= 1.0 { 0 } else { (-pas.log10().floor()) as usize };
    let emprise = Bounds2::from_points(
        [cadre.min, Vec2::new(cadre.max.x, cadre.min.y), cadre.max, Vec2::new(cadre.min.x, cadre.max.y)].map(|p| vp.paper_to_model(p)),
    );
    let (i0, i1) = ((emprise.min.x / pas).ceil() as i64, (emprise.max.x / pas).floor() as i64);
    let (j0, j1) = ((emprise.min.y / pas).ceil() as i64, (emprise.max.y / pas).floor() as i64);
    if i1 - i0 > 500 || j1 - j0 > 500 {
        return Ok(());
    }
    let libre = |b: Bounds2| !libres.iter().any(|z| chevauche(z, &b));
    let interieur = cadre.expand(-1e-9);

    // Les croisillons.
    let (ux, uy) = (Vec2::new(1.0, 0.0).rotate(vp.twist), Vec2::new(0.0, 1.0).rotate(vp.twist));
    for i in i0..=i1 {
        for j in j0..=j1 {
            let c = vp.model_to_paper(Vec2::new(i as f64 * pas, j as f64 * pas));
            let bras = [(c - ux * DEMI_CROIX, c + ux * DEMI_CROIX), (c - uy * DEMI_CROIX, c + uy * DEMI_CROIX)];
            let boite = Bounds2::from_points(bras.iter().flat_map(|(a, b)| [*a, *b]));
            if !(interieur.contains(boite.min) && interieur.contains(boite.max)) || !libre(boite) {
                continue;
            }
            for (a, b) in bras {
                ajouter(s, papier, CALQUE_CARROYAGE, EntityKind::Line(Line { a: v3(a), b: v3(b) }))?;
            }
        }
    }

    // Les coordonnées : les lignes x = cte sortent par le haut, les lignes y = cte par la gauche.
    let lignes = (i0..=i1).map(|i| (i as f64 * pas, true)).chain((j0..=j1).map(|j| (j as f64 * pas, false)));
    for (valeur, verticale) in lignes {
        let (p, q) = if verticale { (Vec2::new(valeur, 0.0), Vec2::new(valeur, 1.0)) } else { (Vec2::new(0.0, valeur), Vec2::new(1.0, valeur)) };
        let (a, b) = (vp.model_to_paper(p), vp.model_to_paper(q));
        let Some((e1, e2)) = segment_dans_rect(a, b - a, cadre) else { continue };
        // L'extrémité au bord haut (verticale) ou gauche (horizontale), et la direction vers l'intérieur.
        let (bord, autre) = if verticale == (e1.y > e2.y) { (e1, e2) } else { (e2, e1) };
        let (bord, autre) = if !verticale && bord.x > autre.x { (autre, bord) } else { (bord, autre) };
        let longueur = bord.dist(autre);
        if longueur < 20.0 {
            continue;
        }
        let u = (autre - bord) * (1.0 / longueur);
        let n = Vec2::new(-u.y, u.x);
        let at = bord + u * 1.5 + n * 0.6;
        let boite = Bounds2::from_points([at, at + u * 14.0, at + n * HAUTEUR_COTE, at + u * 14.0 + n * HAUTEUR_COTE]);
        if !libre(boite) || !(interieur.contains(boite.min) && interieur.contains(boite.max)) {
            continue;
        }
        let prefixe = if verticale { "E" } else { "N" };
        let t = format!("{prefixe} {valeur:.decimales$}");
        ajouter(s, papier, CALQUE_CARROYAGE, texte(at, HAUTEUR_COTE, &t, u.y.atan2(u.x), HAlign::Left, VAlign::Baseline))?;
    }
    Ok(())
}
