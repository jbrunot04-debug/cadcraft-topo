//! Lecture d'un semis de points topographiques (fichier texte ou CSV).

use crate::Vec3;

/// Un point levé : matricule, position 3D et code (nature du point).
#[derive(Clone, Debug, PartialEq)]
pub struct PointTopo {
    pub matricule: String,
    pub p: Vec3,
    pub code: String,
    /// Le n° de la ligne du fichier (1-based).
    pub ligne: usize,
}

/// Le résultat de la lecture : les points valides et les lignes écartées (n° 1-based, raison).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Semis {
    pub points: Vec<PointTopo>,
    pub ignorees: Vec<(usize, String)>,
}

/// Les ordres de colonnes reconnus : M matricule, X, Y, Z, C code. `auto` les essaie.
pub const ORDRES: [&str; 4] = ["MXYZC", "MXYZ", "XYZC", "XYZ"];
/// Au-delà (en valeur absolue), une coordonnée est refusée : aucun chantier n'est si loin.
pub const COORD_MAX: f64 = 1e9;
/// Lignes examinées pour reconnaître l'ordre des colonnes.
const LIGNES_ESSAI: usize = 50;

/// Lit un semis : une ligne par point, colonnes dans l'`ordre` donné (un de [`ORDRES`], ou
/// `auto` pour le reconnaître ; inconnu = `auto`). Séparateur détecté par ligne : `;`, sinon
/// tabulation, sinon espaces (virgule décimale acceptée), sinon `,`. Les lignes vides sont
/// sautées ; les autres lignes illisibles sont rangées dans `ignorees` avec leur raison.
pub fn lire_semis(texte: &str, ordre: &str) -> Semis {
    let lignes: Vec<(usize, &str)> =
        texte.lines().enumerate().map(|(i, l)| (i + 1, l.trim().trim_start_matches('\u{feff}').trim())).filter(|(_, l)| !l.is_empty()).collect();
    let ordre = match ORDRES.iter().find(|o| o.eq_ignore_ascii_case(ordre)) {
        Some(o) => *o,
        None => reconnaitre_ordre(&lignes),
    };
    let mut semis = Semis::default();
    for (n, ligne) in lignes {
        match lire_ligne(ligne, ordre) {
            Ok(mut p) => {
                p.ligne = n;
                semis.points.push(p);
            }
            Err(raison) => semis.ignorees.push((n, raison)),
        }
    }
    semis
}

/// L'ordre qui lit le plus de lignes parmi les premières ; à égalité, celui dont le nombre de
/// colonnes est exactement celui des lignes, puis l'ordre de [`ORDRES`] (matricule d'abord).
fn reconnaitre_ordre(lignes: &[(usize, &str)]) -> &'static str {
    let essai = &lignes[..lignes.len().min(LIGNES_ESSAI)];
    let mut meilleur = (ORDRES[0], 0usize, 0usize);
    for o in ORDRES {
        let valides: Vec<usize> = essai.iter().filter(|(_, l)| lire_ligne(l, o).is_ok()).map(|(_, l)| champs(l).0.len()).collect();
        let exactes = valides.iter().filter(|&&n| n == o.len()).count();
        if (valides.len(), exactes) > (meilleur.1, meilleur.2) {
            meilleur = (o, valides.len(), exactes);
        }
    }
    meilleur.0
}

fn champs(ligne: &str) -> (Vec<&str>, bool) {
    if ligne.contains(';') {
        return (ligne.split(';').map(str::trim).collect(), true);
    }
    if ligne.contains('\t') {
        return (ligne.split('\t').map(str::trim).collect(), true);
    }
    let mots: Vec<&str> = ligne.split_whitespace().collect();
    // Des virgules collées aux mots (« 1, 2, 3 ») séparent ; à l'intérieur des mots, ce sont des
    // virgules décimales (« 100,5 200,5 »).
    let virgule_separe = mots.iter().any(|m| m.starts_with(',') || m.ends_with(','));
    if mots.len() >= 3 && !virgule_separe {
        (mots, true)
    } else if ligne.contains(',') {
        (ligne.split(',').map(str::trim).collect(), false)
    } else {
        (mots, true)
    }
}

fn nombre(champ: &str, virgule_decimale: bool) -> Option<f64> {
    let t = if virgule_decimale { champ.replace(',', ".") } else { champ.to_string() };
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn lire_ligne(ligne: &str, ordre: &str) -> Result<PointTopo, String> {
    let (champs, virgule_decimale) = champs(ligne);
    let colonnes = ordre.chars().filter(|c| *c != 'C').count();
    if champs.len() < colonnes {
        return Err(format!("{} colonnes, {colonnes} attendues au moins", champs.len()));
    }
    let mut pt = PointTopo { matricule: String::new(), p: Vec3::new(0.0, 0.0, 0.0), code: String::new(), ligne: 0 };
    for (c, champ) in ordre.chars().zip(champs.iter()) {
        let lire = |nom: &str| {
            let v = nombre(champ, virgule_decimale).ok_or_else(|| format!("{nom} illisible : « {champ} »"))?;
            if v.abs() > COORD_MAX { Err(format!("{nom} hors limites : « {champ} »")) } else { Ok(v) }
        };
        match c {
            'M' => pt.matricule = (*champ).to_string(),
            'X' => pt.p.x = lire("X")?,
            'Y' => pt.p.y = lire("Y")?,
            'Z' => pt.p.z = lire("Z")?,
            _ => pt.code = (*champ).to_string(),
        }
    }
    Ok(pt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_une_ligne_point_virgule() {
        let s = lire_semis("1;100.0;200.0;50.5;ARB\n", "MXYZC");
        assert_eq!(s.points.len(), 1);
        let p = &s.points[0];
        assert_eq!(p.matricule, "1");
        assert_eq!(p.p, Vec3::new(100.0, 200.0, 50.5));
        assert_eq!(p.code, "ARB");
        assert!(s.ignorees.is_empty());
    }

    #[test]
    fn accepte_tabulations_espaces_et_virgules() {
        for t in ["1\t100.0\t200.0\t50.5\tARB", "1   100.0  200.0 50.5 ARB", "1,100.0,200.0,50.5,ARB"] {
            let s = lire_semis(t, "MXYZC");
            assert_eq!(s.points.len(), 1, "{t}");
            assert_eq!(s.points[0].p, Vec3::new(100.0, 200.0, 50.5), "{t}");
            assert_eq!(s.points[0].code, "ARB", "{t}");
        }
    }

    #[test]
    fn accepte_la_virgule_decimale() {
        let s = lire_semis("2;100,5;200,25;12,3;BOR", "MXYZC");
        assert_eq!(s.points.len(), 1);
        assert_eq!(s.points[0].p, Vec3::new(100.5, 200.25, 12.3));
    }

    #[test]
    fn ecarte_en_tete_et_lignes_invalides_sans_compter_les_vides() {
        let s = lire_semis("MAT;X;Y;Z;CODE\n3;abc;1;2\n\n4;1;2;3;X\n5;nan;1;2\n6;1;inf;2\n", "MXYZC");
        assert_eq!(s.points.len(), 1);
        let lignes: Vec<usize> = s.ignorees.iter().map(|(l, _)| *l).collect();
        assert_eq!(lignes, vec![1, 2, 5, 6]);
    }

    #[test]
    fn espaces_avec_virgule_decimale() {
        let s = lire_semis("1 100,5 200,25 10,2 ARB", "MXYZC");
        assert_eq!(s.points.len(), 1, "{:?}", s.ignorees);
        assert_eq!(s.points[0].p, Vec3::new(100.5, 200.25, 10.2));
        assert_eq!(s.points[0].code, "ARB");
    }

    #[test]
    fn ordre_auto_reconnait_xyz_xyzc_et_mxyzc() {
        let s = lire_semis("10 20 30\n11 21 31\n", "auto");
        assert_eq!(s.points.len(), 2);
        assert_eq!(s.points[0].p, Vec3::new(10.0, 20.0, 30.0));
        let s = lire_semis("10 20 30 ARB\n11 21 31 BOR\n", "auto");
        assert_eq!(s.points[1].code, "BOR");
        assert_eq!(s.points[1].p, Vec3::new(11.0, 21.0, 31.0));
        let s = lire_semis("MAT;X;Y;Z;CODE\n7;10;20;30;ARB\n", "auto");
        assert_eq!(s.points[0].matricule, "7");
        assert_eq!(s.points[0].code, "ARB");
    }

    #[test]
    fn chaque_point_garde_son_numero_de_ligne() {
        let s = lire_semis("entete\n\n1 0 0 1\nbad\n2 1 1 2\n", "MXYZ");
        let lignes: Vec<usize> = s.points.iter().map(|p| p.ligne).collect();
        assert_eq!(lignes, vec![3, 5]);
    }

    #[test]
    fn ecarte_les_coordonnees_demesurees() {
        let s = lire_semis("1;1e300;1e300;0\n2;1;2;3\n", "MXYZ");
        assert_eq!(s.points.len(), 1);
        assert_eq!(s.ignorees[0].0, 1);
    }

    #[test]
    fn respecte_l_ordre_des_colonnes() {
        let s = lire_semis("10 20 30", "XYZ");
        assert_eq!(s.points.len(), 1);
        assert_eq!(s.points[0].p, Vec3::new(10.0, 20.0, 30.0));
        assert_eq!(s.points[0].code, "");
        let s = lire_semis("7 10 20 30", "MXYZ");
        assert_eq!(s.points[0].matricule, "7");
    }
}
