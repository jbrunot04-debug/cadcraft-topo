//! Courbes de niveau d'un MNT.

use std::collections::HashMap;

use super::Tin;
use crate::Vec2;

/// Une courbe de niveau : son altitude, ses points en XY, fermée ou non.
#[derive(Clone, Debug, PartialEq)]
pub struct Courbe {
    pub z: f64,
    pub points: Vec<Vec2>,
    pub fermee: bool,
}

/// Au-delà, on refuse de tracer (équidistance trop petite pour le relief).
pub const MAX_NIVEAUX: usize = 10_000;

/// Le nombre de niveaux entre l'altitude mini et maxi du MNT.
pub fn nombre_de_niveaux(tin: &Tin, equidistance: f64) -> usize {
    if !(equidistance.is_finite() && equidistance > 0.0) {
        return 0;
    }
    let (mut zmin, mut zmax) = (f64::INFINITY, f64::NEG_INFINITY);
    for tri in &tin.triangles {
        for &i in tri {
            if let Some(p) = tin.sommets.get(i as usize).filter(|p| p.z.is_finite()) {
                zmin = zmin.min(p.z);
                zmax = zmax.max(p.z);
            }
        }
    }
    if zmin > zmax {
        return 0;
    }
    let n = (zmax / equidistance).floor() - (zmin / equidistance).ceil() + 1.0;
    if !n.is_finite() || n > (MAX_NIVEAUX + 1) as f64 { MAX_NIVEAUX + 1 } else { n.max(0.0) as usize }
}

/// L'altitude du niveau k, arrondie au nanomètre (17 × 0.1 = 1.7, pas 1.7000000000000002).
fn niveau(k: i64, equidistance: f64) -> f64 {
    let z = k as f64 * equidistance;
    let r = (z * 1e9).round() / 1e9;
    if r.is_finite() { r } else { z }
}

/// Un segment de courbe dans un triangle : ses deux bouts, chacun repéré par l'arête traversée.
type Segment = ((u32, u32), Vec2, (u32, u32), Vec2);

/// Les courbes de niveau de `tin` tous les `equidistance` (altitudes multiples de
/// l'équidistance). Un sommet pile à l'altitude d'une courbe compte comme au-dessus : la courbe
/// passe par lui sans segment en double. Une équidistance nulle, négative ou non finie ne donne
/// rien.
pub fn courbes_de_niveau(tin: &Tin, equidistance: f64) -> Vec<Courbe> {
    if !(equidistance.is_finite() && equidistance > 0.0) || nombre_de_niveaux(tin, equidistance) > MAX_NIVEAUX {
        return Vec::new();
    }
    // PHASE 1 : les segments de chaque triangle, rangés par niveau k (z = k × équidistance).
    let mut par_niveau: HashMap<i64, Vec<Segment>> = HashMap::new();
    for tri in &tin.triangles {
        let Some(v) = tri.iter().map(|&i| tin.sommets.get(i as usize).copied()).collect::<Option<Vec<_>>>() else { continue };
        let zmin = v.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
        let zmax = v.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max);
        if !(zmin.is_finite() && zmax.is_finite()) {
            continue;
        }
        // Une marge d'un niveau de chaque côté, puis le même test que pour les sommets : la
        // division et la multiplication ne tombent pas toujours juste (1.7 / 0.1 = 17, mais
        // 17 × 0.1 > 1.7).
        let k0 = (zmin / equidistance).floor() as i64 - 1;
        let k1 = (zmax / equidistance).floor() as i64 + 1;
        for k in k0..=k1 {
            let niveau = niveau(k, equidistance);
            if niveau <= zmin || niveau > zmax {
                continue;
            }
            let mut bouts: Vec<((u32, u32), Vec2)> = Vec::with_capacity(2);
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let (pa, pb) = (v[a], v[b]);
                if (pa.z >= niveau) != (pb.z >= niveau) {
                    let t = (niveau - pa.z) / (pb.z - pa.z);
                    let cle = (tri[a].min(tri[b]), tri[a].max(tri[b]));
                    bouts.push((cle, Vec2::new(pa.x + t * (pb.x - pa.x), pa.y + t * (pb.y - pa.y))));
                }
            }
            if let [(c1, p1), (c2, p2)] = bouts[..] {
                par_niveau.entry(k).or_default().push((c1, p1, c2, p2));
            }
        }
    }
    // PHASE 2 : chaîner les segments de chaque niveau par leurs arêtes communes.
    let mut niveaux: Vec<i64> = par_niveau.keys().copied().collect();
    niveaux.sort_unstable();
    let mut courbes = Vec::new();
    for k in niveaux {
        let segs = &par_niveau[&k];
        for points_et_fermee in chainer(segs) {
            let (points, fermee) = points_et_fermee;
            if points.len() >= 2 {
                courbes.push(Courbe { z: niveau(k, equidistance), points, fermee });
            }
        }
    }
    courbes
}

fn chainer(segs: &[Segment]) -> Vec<(Vec<Vec2>, bool)> {
    let mut par_arete: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, (c1, _, c2, _)) in segs.iter().enumerate() {
        par_arete.entry(*c1).or_default().push(i);
        par_arete.entry(*c2).or_default().push(i);
    }
    let mut vu = vec![false; segs.len()];
    let mut sortie = Vec::new();
    // Les bouts libres (bord du MNT) d'abord : courbes ouvertes ; puis le reste : boucles.
    let mut departs: Vec<(usize, (u32, u32))> = Vec::new();
    for (i, (c1, _, c2, _)) in segs.iter().enumerate() {
        for c in [c1, c2] {
            if par_arete.get(c).is_some_and(|v| v.len() == 1) {
                departs.push((i, *c));
            }
        }
    }
    let ouvertes = departs.len();
    departs.extend(segs.iter().enumerate().map(|(i, s)| (i, s.0)));
    for (n, (depart, cle_entree)) in departs.into_iter().enumerate() {
        if vu[depart] {
            continue;
        }
        let mut points: Vec<Vec2> = Vec::new();
        let (mut s, mut entree) = (depart, cle_entree);
        loop {
            vu[s] = true;
            let (c1, p1, c2, p2) = segs[s];
            let (pe, cs, ps) = if c1 == entree { (p1, c2, p2) } else { (p2, c1, p1) };
            ajouter(&mut points, pe);
            ajouter(&mut points, ps);
            match par_arete.get(&cs).and_then(|v| v.iter().copied().find(|&j| !vu[j])) {
                Some(j) => {
                    s = j;
                    entree = cs;
                }
                None => break,
            }
        }
        let fermee = n >= ouvertes;
        if fermee && points.len() > 2 && points.first().zip(points.last()).is_some_and(|(a, b)| a.dist(*b) <= 1e-9) {
            points.pop();
        }
        sortie.push((points, fermee));
    }
    sortie
}

fn ajouter(points: &mut Vec<Vec2>, p: Vec2) {
    if !points.last().is_some_and(|d| d.dist(p) <= 1e-9) {
        points.push(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Vec3;
    use crate::topo::trianguler;

    fn cone() -> Tin {
        let mut pts = vec![Vec3::new(0.0, 0.0, 10.0)];
        pts.extend((0..16).map(|i| {
            let a = i as f64 * std::f64::consts::TAU / 16.0;
            Vec3::new(10.0 * a.cos(), 10.0 * a.sin(), 0.0)
        }));
        trianguler(&pts, &[], None).unwrap()
    }

    fn pas_de_doublon_consecutif(c: &Courbe) -> bool {
        c.points.windows(2).all(|w| w[0].dist(w[1]) > 1e-9)
    }

    #[test]
    fn un_cone_donne_des_courbes_fermees_concentriques() {
        let cs = courbes_de_niveau(&cone(), 2.0);
        let mut z: Vec<f64> = cs.iter().map(|c| c.z).collect();
        z.sort_by(f64::total_cmp);
        assert_eq!(z, vec![2.0, 4.0, 6.0, 8.0]);
        assert!(cs.iter().all(|c| c.fermee && c.points.len() >= 16 && pas_de_doublon_consecutif(c)));
        let rayon = |z: f64| {
            let c = cs.iter().find(|c| c.z == z).unwrap();
            c.points.iter().map(|p| p.dist(Vec2::ZERO)).sum::<f64>() / c.points.len() as f64
        };
        assert!(rayon(2.0) > rayon(4.0) && rayon(4.0) > rayon(6.0) && rayon(6.0) > rayon(8.0));
    }

    #[test]
    fn un_plan_incline_donne_des_droites_ouvertes() {
        let pts: Vec<Vec3> = (0..=10).flat_map(|i| (0..=10).map(move |j| Vec3::new(i as f64, j as f64, i as f64))).collect();
        let cs = courbes_de_niveau(&trianguler(&pts, &[], None).unwrap(), 1.0);
        for z in 1..=9 {
            let c: Vec<&Courbe> = cs.iter().filter(|c| c.z == z as f64).collect();
            assert_eq!(c.len(), 1, "une seule courbe à z = {z}");
            assert!(!c[0].fermee);
            assert!(c[0].points.iter().all(|p| (p.x - z as f64).abs() < 1e-9), "z = {z}");
            assert!(pas_de_doublon_consecutif(c[0]));
        }
        for z in [0.0, 10.0] {
            let c: Vec<&Courbe> = cs.iter().filter(|c| c.z == z).collect();
            assert!(c.len() <= 1, "z = {z} : {} courbes", c.len());
            assert!(c.iter().all(|c| pas_de_doublon_consecutif(c)));
        }
    }

    /// Un sommet à 1.7 avec une équidistance de 0.1 : 1.7 / 0.1 = 17 mais 17 × 0.1 > 1.7.
    #[test]
    fn une_courbe_par_un_sommet_reste_continue_malgre_l_arrondi() {
        let pts = [(0.0, 0.0, 1.7), (10.0, 0.0, 1.8), (5.0, 8.0, 1.8), (5.0, -8.0, 1.8), (-5.0, 8.0, 1.6), (-5.0, -8.0, 1.6), (-10.0, 0.0, 1.6)]
            .map(|(x, y, z)| Vec3::new(x, y, z));
        let cs = courbes_de_niveau(&trianguler(&pts, &[], None).unwrap(), 0.1);
        let c17: Vec<&Courbe> = cs.iter().filter(|c| (c.z - 1.7).abs() < 1e-6).collect();
        assert_eq!(c17.len(), 1, "{c17:?}");
        assert_eq!(c17[0].z, 1.7, "altitude arrondie");
    }

    #[test]
    fn trop_de_niveaux_ne_donne_rien() {
        assert!(courbes_de_niveau(&cone(), 1e-300).is_empty());
        assert!(nombre_de_niveaux(&cone(), 1e-5) > MAX_NIVEAUX);
        assert_eq!(nombre_de_niveaux(&cone(), 2.0), 6, "0, 2, 4, 6, 8 et 10");
    }

    #[test]
    fn une_equidistance_invalide_ne_donne_rien() {
        assert!(courbes_de_niveau(&cone(), 0.0).is_empty());
        assert!(courbes_de_niveau(&cone(), f64::NAN).is_empty());
    }
}
