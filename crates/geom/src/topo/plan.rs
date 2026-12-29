//! Géométrie de mise en page : formats de papier, pas « ronds », découpage d'un axe en planches,
//! droite clippée par un rectangle.

use crate::{Bounds2, Vec2};

/// Les formats ISO A, en mm, en portrait (largeur, hauteur).
pub const FORMATS: [(&str, f64, f64); 5] =
    [("A4", 210.0, 297.0), ("A3", 297.0, 420.0), ("A2", 420.0, 594.0), ("A1", 594.0, 841.0), ("A0", 841.0, 1189.0)];

/// La taille d'un format (« A3 », sans casse) en mm, tournée en paysage si demandé.
pub fn format_papier(nom: &str, paysage: bool) -> Option<(f64, f64)> {
    let (_, l, h) = FORMATS.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(nom.trim()))?;
    Some(if paysage { (*h, *l) } else { (*l, *h) })
}

/// Le plus petit pas 1, 2 ou 5 × 10ⁿ qui atteint `min` ; 1 quand `min` n'est pas un nombre > 0.
pub fn pas_rond(min: f64) -> f64 {
    if !(min.is_finite() && min > 0.0) {
        return 1.0;
    }
    let base = 10f64.powf(min.log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        let pas = m * base;
        if pas >= min * (1.0 - 1e-12) {
            return pas;
        }
    }
    10.0 * base
}

/// Un cadre posé sur un axe : son centre et son orientation (radians, sens trigonométrique).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CadreAxe {
    pub centre: Vec2,
    pub rotation: f64,
}

/// Découpe l'axe (polyligne) en cadres de `longueur`, chacun décalé de
/// `longueur × (1 − recouvrement)` (recouvrement borné à 0..0,9), le dernier calé sur la fin de
/// l'axe. Le centre d'un cadre est le milieu de la corde entre ses deux abscisses, sa rotation
/// l'angle de cette corde. Un axe plus court qu'un cadre en donne un ; un axe sans
/// longueur ou une longueur non positive n'en donne aucun.
pub fn decouper_axe(axe: &[Vec2], longueur: f64, recouvrement: f64) -> Vec<CadreAxe> {
    let pts: Vec<Vec2> = axe.iter().copied().filter(|p| p.is_finite()).collect();
    let mut cumul = Vec::with_capacity(pts.len());
    let mut total = 0.0;
    for (i, p) in pts.iter().enumerate() {
        if i > 0 {
            total += pts[i - 1].dist(*p);
        }
        cumul.push(total);
    }
    if !(longueur.is_finite() && longueur > 0.0) || total <= 1e-12 {
        return Vec::new();
    }
    let recouvrement = if recouvrement.is_finite() { recouvrement.clamp(0.0, 0.9) } else { 0.0 };
    let pas = longueur * (1.0 - recouvrement);
    let n = if total <= longueur { 1 } else { ((total - longueur) / pas - 1e-9).ceil() as usize + 1 };
    let point = |s: f64| -> Vec2 {
        let s = s.clamp(0.0, total);
        let i = cumul.partition_point(|&c| c < s).clamp(1, pts.len() - 1);
        let (a, b) = (pts[i - 1], pts[i]);
        let l = cumul[i] - cumul[i - 1];
        if l <= 1e-12 { a } else { a + (b - a) * ((s - cumul[i - 1]) / l) }
    };
    (0..n)
        .map(|i| {
            let debut = (i as f64 * pas).min((total - longueur).max(0.0));
            let (a, b) = (point(debut), point((debut + longueur).min(total)));
            let d = b - a;
            CadreAxe { centre: (a + b) * 0.5, rotation: d.y.atan2(d.x) }
        })
        .collect()
}

/// La partie de la droite `p + t·d` qui est dans le rectangle `r`, ou `None`.
pub fn segment_dans_rect(p: Vec2, d: Vec2, r: Bounds2) -> Option<(Vec2, Vec2)> {
    if !(p.is_finite() && d.is_finite()) || d.x.abs() + d.y.abs() < 1e-15 {
        return None;
    }
    let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
    for (pi, di, lo, hi) in [(p.x, d.x, r.min.x, r.max.x), (p.y, d.y, r.min.y, r.max.y)] {
        if di.abs() < 1e-15 {
            if pi < lo || pi > hi {
                return None;
            }
        } else {
            let (a, b) = ((lo - pi) / di, (hi - pi) / di);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    (t0 <= t1).then(|| (p + d * t0, p + d * t1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proche(a: Vec2, b: Vec2) -> bool {
        a.dist(b) < 1e-9
    }

    #[test]
    fn formats_iso_a_dans_les_deux_orientations() {
        assert_eq!(format_papier("A3", true), Some((420.0, 297.0)));
        assert_eq!(format_papier("a0", false), Some((841.0, 1189.0)));
        assert_eq!(format_papier("A4", false), Some((210.0, 297.0)));
        assert_eq!(format_papier("B5", true), None);
    }

    #[test]
    fn pas_rond_un_deux_cinq() {
        assert_eq!(pas_rond(37.0), 50.0);
        assert_eq!(pas_rond(0.3), 0.5);
        assert_eq!(pas_rond(200.0), 200.0);
        assert_eq!(pas_rond(101.0), 200.0);
        assert_eq!(pas_rond(-3.0), 1.0);
        assert_eq!(pas_rond(f64::NAN), 1.0);
    }

    #[test]
    fn un_axe_droit_est_decoupe_avec_recouvrement() {
        let axe = [Vec2::new(0.0, 0.0), Vec2::new(250.0, 0.0)];
        let c = decouper_axe(&axe, 100.0, 0.1);
        assert_eq!(c.len(), 3);
        let x: Vec<f64> = c.iter().map(|c| c.centre.x).collect();
        assert!((x[0] - 50.0).abs() < 1e-9 && (x[1] - 140.0).abs() < 1e-9 && (x[2] - 200.0).abs() < 1e-9, "{x:?}");
        assert!(c.iter().all(|c| c.rotation.abs() < 1e-12));
    }

    #[test]
    fn un_axe_vertical_tourne_les_cadres() {
        let c = decouper_axe(&[Vec2::new(0.0, 0.0), Vec2::new(0.0, 80.0)], 100.0, 0.1);
        assert_eq!(c.len(), 1);
        assert!(proche(c[0].centre, Vec2::new(0.0, 40.0)));
        assert!((c[0].rotation - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    }

    #[test]
    fn un_axe_coude_suit_chaque_troncon() {
        let axe = [Vec2::new(0.0, 0.0), Vec2::new(100.0, 0.0), Vec2::new(100.0, 100.0)];
        let c = decouper_axe(&axe, 100.0, 0.0);
        assert_eq!(c.len(), 2);
        assert!(proche(c[0].centre, Vec2::new(50.0, 0.0)));
        assert!(proche(c[1].centre, Vec2::new(100.0, 50.0)));
    }

    #[test]
    fn un_axe_sans_longueur_ne_donne_rien() {
        assert!(decouper_axe(&[], 100.0, 0.1).is_empty());
        assert!(decouper_axe(&[Vec2::new(1.0, 1.0)], 100.0, 0.1).is_empty());
        assert!(decouper_axe(&[Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0)], 0.0, 0.1).is_empty());
    }

    #[test]
    fn droite_clippee_par_un_rectangle() {
        let r = Bounds2::new(Vec2::new(0.0, 0.0), Vec2::new(10.0, 10.0));
        let (a, b) = segment_dans_rect(Vec2::new(5.0, 50.0), Vec2::new(0.0, 1.0), r).unwrap();
        assert!(proche(a, Vec2::new(5.0, 0.0)) && proche(b, Vec2::new(5.0, 10.0)), "{a:?} {b:?}");
        assert!(segment_dans_rect(Vec2::new(20.0, 0.0), Vec2::new(0.0, 1.0), r).is_none());
        let (a, b) = segment_dans_rect(Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0), r).unwrap();
        assert!(proche(a, Vec2::new(0.0, 0.0)) && proche(b, Vec2::new(10.0, 10.0)));
    }
}
