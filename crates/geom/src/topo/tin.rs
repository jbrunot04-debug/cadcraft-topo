//! Triangulation de Delaunay d'un semis (MNT), avec lignes de rupture et longueur maximale
//! d'arête.

use crate::Vec3;

/// Un MNT : des sommets 3D et des triangles (indices de sommets, sens trigonométrique en XY).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tin {
    pub sommets: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

/// Pas de voisin (bord de la triangulation).
const AUCUN: u32 = u32::MAX;
/// Subdivisions maximales d'un segment de rupture pour qu'il devienne une arête.
const PROFONDEUR_RUPTURE: u32 = 12;

/// Triangule `points` (Delaunay en XY). Les `ruptures` (polylignes 3D) deviennent des arêtes du
/// MNT : leurs sommets sont insérés, puis leurs segments sont coupés en deux tant qu'ils ne sont
/// pas des arêtes (Z interpolé le long du segment). Avec `arete_max`, les triangles du bord dont
/// l'arête extérieure est plus longue sont retirés, de proche en proche, pour ne pas fermer les
/// concavités. Les points confondus en XY (< 1e-9 près) ne comptent qu'une fois.
pub fn trianguler(points: &[Vec3], ruptures: &[Vec<Vec3>], arete_max: Option<f64>) -> Result<Tin, String> {
    let tous: Vec<Vec3> =
        points.iter().chain(ruptures.iter().flatten()).copied().filter(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite()).collect();
    if tous.len() < 3 {
        return Err("MNT impossible : il faut au moins 3 points".into());
    }
    let mut t = Triangulation::nouvelle(&tous);
    // Insertion dans l'ordre d'une grille parcourue en serpentin : les marches restent courtes.
    for i in ordre_serpentin(&tous) {
        t.inserer(tous[i]);
    }
    for r in ruptures {
        let ids: Vec<u32> = r.iter().filter(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite()).map(|p| t.inserer(*p)).collect();
        for w in ids.windows(2) {
            if let [a, b] = *w {
                t.forcer_arete(a, b, PROFONDEUR_RUPTURE);
            }
        }
    }
    t.retirer_super_triangle();
    if let Some(max) = arete_max.filter(|m| m.is_finite() && *m > 0.0) {
        t.eroder_bord(max);
    }
    let tin = t.en_tin();
    if tin.triangles.is_empty() {
        return Err("MNT impossible : les points sont alignés".into());
    }
    Ok(tin)
}

fn ordre_serpentin(pts: &[Vec3]) -> Vec<usize> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in pts {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    let n = (pts.len() as f64).sqrt().ceil().max(1.0);
    let cx = ((x1 - x0) / n).max(1e-12);
    let cy = ((y1 - y0) / n).max(1e-12);
    let mut cles: Vec<(i64, i64, usize)> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let ligne = ((p.y - y0) / cy).floor() as i64;
            let col = ((p.x - x0) / cx).floor() as i64;
            (ligne, if ligne % 2 == 0 { col } else { -col }, i)
        })
        .collect();
    cles.sort_unstable();
    cles.into_iter().map(|(_, _, i)| i).collect()
}

/// (b - a) × (c - a) : > 0 quand c est à gauche de a→b.
fn orient(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

/// > 0 quand `d` est strictement dans le cercle circonscrit du triangle direct (a, b, c).
fn dans_cercle(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> f64 {
    let (adx, ady) = (a.0 - d.0, a.1 - d.1);
    let (bdx, bdy) = (b.0 - d.0, b.1 - d.1);
    let (cdx, cdy) = (c.0 - d.0, c.1 - d.1);
    let ad = adx * adx + ady * ady;
    let bd = bdx * bdx + bdy * bdy;
    let cd = cdx * cdx + cdy * cdy;
    adx * (bdy * cd - bd * cdy) - ady * (bdx * cd - bd * cdx) + ad * (bdx * cdy - bdy * cdx)
}

/// Triangulation en cours : coordonnées recentrées (précision en Lambert 93), triangles avec
/// leurs voisins (`voisins[t][i]` est en face du sommet `i`).
struct Triangulation {
    origine: (f64, f64),
    xy: Vec<(f64, f64)>,
    z: Vec<f64>,
    tris: Vec<[u32; 3]>,
    voisins: Vec<[u32; 3]>,
    vivant: Vec<bool>,
    /// Un triangle vivant qui touche chaque sommet (pour tourner autour).
    tri_du_sommet: Vec<u32>,
    dernier: u32,
    /// Les 3 sommets du super-triangle.
    nb_super: u32,
}

impl Triangulation {
    fn nouvelle(pts: &[Vec3]) -> Self {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for p in pts {
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
        let origine = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let m = (x1 - x0).max(y1 - y0).max(1e-9) * 1000.0;
        let xy = vec![(-m, -m), (m, -m), (0.0, m)];
        let mut t = Triangulation {
            origine,
            xy,
            z: vec![0.0; 3],
            tris: vec![[0, 1, 2]],
            voisins: vec![[AUCUN; 3]],
            vivant: vec![true],
            tri_du_sommet: vec![0; 3],
            dernier: 0,
            nb_super: 3,
        };
        t.xy.reserve(pts.len());
        t
    }

    fn sommet(&self, i: u32) -> (f64, f64) {
        self.xy[i as usize]
    }

    fn coins(&self, t: u32) -> [(f64, f64); 3] {
        self.tris[t as usize].map(|i| self.sommet(i))
    }

    /// Le triangle qui contient `p` : marche depuis le dernier, repli sur un balayage.
    fn localiser(&self, p: (f64, f64)) -> Option<u32> {
        let mut t = if self.vivant.get(self.dernier as usize).copied().unwrap_or(false) { self.dernier } else { self.premier_vivant()? };
        for _ in 0..self.tris.len() + 16 {
            let v = self.tris[t as usize];
            let mut suivant = None;
            for i in 0..3 {
                let a = self.sommet(v[(i + 1) % 3]);
                let b = self.sommet(v[(i + 2) % 3]);
                if orient(a, b, p) < 0.0 {
                    let n = self.voisins[t as usize][i];
                    if n != AUCUN {
                        suivant = Some(n);
                        break;
                    }
                }
            }
            match suivant {
                Some(n) => t = n,
                None => return Some(t),
            }
        }
        (0..self.tris.len() as u32).find(|&t| self.vivant[t as usize] && self.contient(t, p))
    }

    fn premier_vivant(&self) -> Option<u32> {
        self.vivant.iter().position(|v| *v).map(|i| i as u32)
    }

    fn contient(&self, t: u32, p: (f64, f64)) -> bool {
        let [a, b, c] = self.coins(t);
        orient(a, b, p) >= 0.0 && orient(b, c, p) >= 0.0 && orient(c, a, p) >= 0.0
    }

    /// Insère `p` et renvoie son indice ; un point confondu avec un sommet renvoie ce sommet.
    fn inserer(&mut self, p: Vec3) -> u32 {
        let q = (p.x - self.origine.0, p.y - self.origine.1);
        let Some(t0) = self.localiser(q) else { return 0 };
        for &v in &self.tris[t0 as usize] {
            let s = self.sommet(v);
            if (s.0 - q.0).abs() < 1e-9 && (s.1 - q.1).abs() < 1e-9 {
                return v;
            }
        }
        let id = self.xy.len() as u32;
        self.xy.push(q);
        self.z.push(p.z);
        self.tri_du_sommet.push(t0);

        // PHASE 1 : la cavité (triangles dont le cercle contient p), connexe depuis t0.
        let mut mauvais = vec![t0];
        let mut dans = std::collections::HashSet::from([t0]);
        let mut k = 0;
        while k < mauvais.len() {
            let t = mauvais[k];
            k += 1;
            for &n in &self.voisins[t as usize] {
                if n != AUCUN && !dans.contains(&n) {
                    let [a, b, c] = self.coins(n);
                    if dans_cercle(a, b, c, q) > 0.0 {
                        dans.insert(n);
                        mauvais.push(n);
                    }
                }
            }
        }
        // PHASE 2 : le bord de la cavité, puis un triangle (a, b, p) par arête du bord.
        let mut bord: Vec<(u32, u32, u32)> = Vec::new();
        for &t in &mauvais {
            let v = self.tris[t as usize];
            for i in 0..3 {
                let n = self.voisins[t as usize][i];
                if n == AUCUN || !dans.contains(&n) {
                    bord.push((v[(i + 1) % 3], v[(i + 2) % 3], n));
                }
            }
            self.vivant[t as usize] = false;
        }
        let mut par_debut: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut par_fin: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut nouveaux = Vec::with_capacity(bord.len());
        for &(a, b, n) in &bord {
            let nt = self.tris.len() as u32;
            self.tris.push([a, b, id]);
            self.voisins.push([AUCUN, AUCUN, n]);
            self.vivant.push(true);
            if n != AUCUN {
                for j in 0..3 {
                    let w = self.voisins[n as usize][j];
                    if w != AUCUN && dans.contains(&w) {
                        let nv = self.tris[n as usize];
                        // L'arête de n en face de j est (b, a) : c'est celle qu'on remplace.
                        if nv[(j + 1) % 3] == b && nv[(j + 2) % 3] == a {
                            self.voisins[n as usize][j] = nt;
                        }
                    }
                }
            }
            par_debut.insert(a, nt);
            par_fin.insert(b, nt);
            self.tri_du_sommet[a as usize] = nt;
            self.tri_du_sommet[b as usize] = nt;
            nouveaux.push((nt, a, b));
        }
        for (nt, a, b) in nouveaux {
            // En face de a : l'arête (b, p), partagée avec le triangle qui commence en b.
            self.voisins[nt as usize][0] = par_debut.get(&b).copied().unwrap_or(AUCUN);
            // En face de b : l'arête (p, a), partagée avec le triangle qui finit en a.
            self.voisins[nt as usize][1] = par_fin.get(&a).copied().unwrap_or(AUCUN);
            self.tri_du_sommet[id as usize] = nt;
            self.dernier = nt;
        }
        id
    }

    /// Les triangles vivants autour du sommet `a`.
    fn autour(&self, a: u32) -> Vec<u32> {
        let depart = self.tri_du_sommet[a as usize];
        if !self.vivant[depart as usize] {
            return (0..self.tris.len() as u32).filter(|&t| self.vivant[t as usize] && self.tris[t as usize].contains(&a)).collect();
        }
        let mut vus = vec![depart];
        let mut pile = vec![depart];
        while let Some(t) = pile.pop() {
            for &n in &self.voisins[t as usize] {
                if n != AUCUN && self.vivant[n as usize] && self.tris[n as usize].contains(&a) && !vus.contains(&n) {
                    vus.push(n);
                    pile.push(n);
                }
            }
        }
        vus
    }

    fn a_arete(&self, a: u32, b: u32) -> bool {
        self.autour(a).iter().any(|&t| self.tris[t as usize].contains(&b))
    }

    fn forcer_arete(&mut self, a: u32, b: u32, profondeur: u32) {
        if a == b || self.a_arete(a, b) || profondeur == 0 {
            return;
        }
        let (pa, pb) = (self.sommet(a), self.sommet(b));
        let m =
            Vec3::new((pa.0 + pb.0) / 2.0 + self.origine.0, (pa.1 + pb.1) / 2.0 + self.origine.1, (self.z[a as usize] + self.z[b as usize]) / 2.0);
        let im = self.inserer(m);
        self.forcer_arete(a, im, profondeur - 1);
        self.forcer_arete(im, b, profondeur - 1);
    }

    fn retirer_super_triangle(&mut self) {
        for t in 0..self.tris.len() {
            if self.vivant[t] && self.tris[t].iter().any(|&v| v < self.nb_super) {
                self.vivant[t] = false;
            }
        }
    }

    fn est_bord(&self, t: usize, i: usize) -> bool {
        let n = self.voisins[t][i];
        n == AUCUN || !self.vivant[n as usize]
    }

    fn longueur(&self, a: u32, b: u32) -> f64 {
        let (p, q) = (self.sommet(a), self.sommet(b));
        ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt()
    }

    /// Retire de proche en proche les triangles dont une arête au bord dépasse `max`.
    fn eroder_bord(&mut self, max: f64) {
        let mut file: Vec<usize> = (0..self.tris.len()).filter(|&t| self.vivant[t]).collect();
        while let Some(t) = file.pop() {
            if !self.vivant[t] {
                continue;
            }
            let v = self.tris[t];
            let trop_long = (0..3).any(|i| self.est_bord(t, i) && self.longueur(v[(i + 1) % 3], v[(i + 2) % 3]) > max);
            if trop_long {
                self.vivant[t] = false;
                for &n in &self.voisins[t] {
                    if n != AUCUN && self.vivant[n as usize] {
                        file.push(n as usize);
                    }
                }
            }
        }
    }

    /// Le MNT final : seulement les sommets utilisés, renumérotés.
    fn en_tin(&self) -> Tin {
        let mut nouvel = vec![AUCUN; self.xy.len()];
        let mut tin = Tin::default();
        for t in 0..self.tris.len() {
            if !self.vivant[t] {
                continue;
            }
            let mut tri = [0u32; 3];
            for (k, &v) in self.tris[t].iter().enumerate() {
                if nouvel[v as usize] == AUCUN {
                    nouvel[v as usize] = tin.sommets.len() as u32;
                    let (x, y) = self.sommet(v);
                    tin.sommets.push(Vec3::new(x + self.origine.0, y + self.origine.1, self.z[v as usize]));
                }
                tri[k] = nouvel[v as usize];
            }
            tin.triangles.push(tri);
        }
        tin
    }
}

impl Tin {
    /// L'altitude interpolée (plan du triangle) en (x, y), `None` hors du MNT.
    pub fn altitude(&self, x: f64, y: f64) -> Option<f64> {
        let p = (x, y);
        for tri in &self.triangles {
            let [a, b, c] = tri.map(|i| self.sommets.get(i as usize).copied().unwrap_or(Vec3::new(f64::NAN, f64::NAN, f64::NAN)));
            if x < a.x.min(b.x).min(c.x) - 1e-9
                || x > a.x.max(b.x).max(c.x) + 1e-9
                || y < a.y.min(b.y).min(c.y) - 1e-9
                || y > a.y.max(b.y).max(c.y) + 1e-9
            {
                continue;
            }
            let (pa, pb, pc) = ((a.x, a.y), (b.x, b.y), (c.x, c.y));
            let aire = orient(pa, pb, pc);
            if aire.abs() < 1e-18 {
                continue;
            }
            let tol = -1e-9 * aire.abs();
            let wa = orient(pb, pc, p) / aire;
            let wb = orient(pc, pa, p) / aire;
            let wc = orient(pa, pb, p) / aire;
            if wa * aire.abs() >= tol && wb * aire.abs() >= tol && wc * aire.abs() >= tol {
                return Some(wa * a.z + wb * b.z + wc * c.z);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aire(t: &Tin, tri: &[u32; 3]) -> f64 {
        let [a, b, c] = tri.map(|i| t.sommets[i as usize]);
        ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)) / 2.0
    }

    /// Pseudo-aléatoire déterministe (LCG).
    fn semis_aleatoire(n: usize, dx: f64, dy: f64) -> Vec<Vec3> {
        let mut g: u64 = 12345;
        let mut r = || {
            g = g.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (g >> 11) as f64 / (1u64 << 53) as f64
        };
        (0..n).map(|_| Vec3::new(dx + r() * 100.0, dy + r() * 100.0, r() * 10.0)).collect()
    }

    fn arete_max_de(t: &Tin) -> f64 {
        t.triangles
            .iter()
            .flat_map(|tri| [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])])
            .map(|(a, b)| t.sommets[a as usize].xy().dist(t.sommets[b as usize].xy()))
            .fold(0.0, f64::max)
    }

    #[test]
    fn carre_et_centre_donnent_quatre_triangles_qui_couvrent_le_carre() {
        let pts = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (5.0, 5.0)].map(|(x, y)| Vec3::new(x, y, 1.0));
        let t = trianguler(&pts, &[], None).unwrap();
        assert_eq!(t.triangles.len(), 4);
        let total: f64 = t.triangles.iter().map(|tri| aire(&t, tri)).sum();
        assert!((total - 100.0).abs() < 1e-9, "{total}");
        assert!(t.triangles.iter().all(|tri| aire(&t, tri) > 0.0), "sens trigonométrique");
    }

    #[test]
    fn aucun_sommet_dans_un_cercle_circonscrit() {
        let t = trianguler(&semis_aleatoire(200, 0.0, 0.0), &[], None).unwrap();
        assert!(t.triangles.len() > 300);
        for tri in &t.triangles {
            let [a, b, c] = tri.map(|i| t.sommets[i as usize].xy());
            let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
            let (a2, b2, c2) = (a.x * a.x + a.y * a.y, b.x * b.x + b.y * b.y, c.x * c.x + c.y * c.y);
            let ux = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
            let uy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
            let r = ((a.x - ux).powi(2) + (a.y - uy).powi(2)).sqrt();
            for p in &t.sommets {
                let dist = ((p.x - ux).powi(2) + (p.y - uy).powi(2)).sqrt();
                assert!(dist >= r * (1.0 - 1e-9), "sommet {p:?} dans le cercle de {tri:?}");
            }
        }
    }

    #[test]
    fn les_coordonnees_lambert_93_donnent_la_meme_triangulation() {
        let local = trianguler(&semis_aleatoire(200, 0.0, 0.0), &[], None).unwrap();
        let l93 = trianguler(&semis_aleatoire(200, 700_000.0, 6_600_000.0), &[], None).unwrap();
        assert_eq!(local.triangles.len(), l93.triangles.len());
    }

    #[test]
    fn refuse_moins_de_trois_points_ou_des_points_alignes() {
        let deux = [Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0)];
        assert!(trianguler(&deux, &[], None).unwrap_err().contains("MNT impossible"));
        let alignes: Vec<Vec3> = (0..5).map(|i| Vec3::new(i as f64, 2.0 * i as f64, 0.0)).collect();
        assert!(trianguler(&alignes, &[], None).unwrap_err().contains("MNT impossible"));
    }

    #[test]
    fn la_ligne_de_rupture_impose_son_arete() {
        // A(0,0) et D(9,9) en bas, B(10,0) et C(0,10) en haut : Delaunay choisit la diagonale AD.
        let pts = [Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 10.0), Vec3::new(0.0, 10.0, 10.0), Vec3::new(9.0, 9.0, 0.0)];
        let sans = trianguler(&pts, &[], None).unwrap();
        assert!(sans.altitude(5.0, 5.0).unwrap().abs() < 1e-9, "diagonale AD sans rupture");
        let rupture = vec![Vec3::new(10.0, 0.0, 10.0), Vec3::new(0.0, 10.0, 10.0)];
        let avec = trianguler(&pts, &[rupture], None).unwrap();
        for (x, y) in [(5.0, 5.0), (3.0, 7.0), (8.0, 2.0)] {
            let z = avec.altitude(x, y).unwrap();
            assert!((z - 10.0).abs() < 1e-9, "({x},{y}) sur la rupture : {z}");
        }
    }

    #[test]
    fn la_longueur_max_d_arete_ne_ferme_pas_les_concavites() {
        let pts: Vec<Vec3> = (0..=4)
            .flat_map(|i| (0..=4).map(move |j| (i, j)))
            .filter(|(i, j)| !(*i >= 2 && *j >= 2))
            .map(|(i, j)| Vec3::new(i as f64 * 10.0, j as f64 * 10.0, 0.0))
            .collect();
        let brut = trianguler(&pts, &[], None).unwrap();
        assert!(arete_max_de(&brut) > 15.0);
        let t = trianguler(&pts, &[], Some(15.0)).unwrap();
        assert!(!t.triangles.is_empty());
        assert!(arete_max_de(&t) <= 15.0, "{}", arete_max_de(&t));
    }

    #[test]
    fn altitude_interpole_dans_le_plan_et_rien_dehors() {
        let pts: Vec<Vec3> =
            [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (4.0, 6.0)].iter().map(|&(x, y)| Vec3::new(x, y, x + 2.0 * y)).collect();
        let t = trianguler(&pts, &[], None).unwrap();
        assert!((t.altitude(3.0, 4.0).unwrap() - 11.0).abs() < 1e-9);
        assert!((t.altitude(7.5, 1.25).unwrap() - 10.0).abs() < 1e-9);
        assert!(t.altitude(-1.0, 5.0).is_none());
    }
}
