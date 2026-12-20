//! Lecture d'un semis de points topographiques (fichier texte ou CSV).

use crate::Vec3;

/// Un point levé : matricule, position 3D et code (nature du point).
#[derive(Clone, Debug, PartialEq)]
pub struct PointTopo {
    pub matricule: String,
    pub p: Vec3,
    pub code: String,
}

/// Le résultat de la lecture : les points valides et les lignes écartées (n° 1-based, raison).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Semis {
    pub points: Vec<PointTopo>,
    pub ignorees: Vec<(usize, String)>,
}

/// Les ordres de colonnes reconnus : M matricule, X, Y, Z, C code.
pub const ORDRES: [&str; 4] = ["MXYZC", "MXYZ", "XYZ", "XYZC"];

/// Lit un semis : une ligne par point, colonnes dans l'`ordre` donné (un de [`ORDRES`], sinon
/// `MXYZC`). Séparateur détecté par ligne : `;`, sinon tabulation, sinon `,`, sinon espaces.
/// Quand le séparateur n'est pas `,`, la virgule décimale est acceptée. Les lignes vides sont
/// sautées ; les autres lignes illisibles sont rangées dans `ignorees` avec leur raison.
pub fn lire_semis(texte: &str, ordre: &str) -> Semis {
    let ordre = ORDRES.iter().find(|o| o.eq_ignore_ascii_case(ordre)).copied().unwrap_or("MXYZC");
    let mut semis = Semis::default();
    for (i, brute) in texte.lines().enumerate() {
        let ligne = brute.trim().trim_start_matches('\u{feff}');
        if ligne.is_empty() {
            continue;
        }
        match lire_ligne(ligne, ordre) {
            Ok(p) => semis.points.push(p),
            Err(raison) => semis.ignorees.push((i + 1, raison)),
        }
    }
    semis
}

fn champs(ligne: &str) -> (Vec<&str>, bool) {
    if ligne.contains(';') {
        (ligne.split(';').map(str::trim).collect(), true)
    } else if ligne.contains('\t') {
        (ligne.split('\t').map(str::trim).collect(), true)
    } else if ligne.contains(',') {
        (ligne.split(',').map(str::trim).collect(), false)
    } else {
        (ligne.split_whitespace().collect(), true)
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
    let mut pt = PointTopo { matricule: String::new(), p: Vec3::new(0.0, 0.0, 0.0), code: String::new() };
    for (c, champ) in ordre.chars().zip(champs.iter()) {
        let lire = |nom: &str| nombre(champ, virgule_decimale).ok_or_else(|| format!("{nom} illisible : « {champ} »"));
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
    fn respecte_l_ordre_des_colonnes() {
        let s = lire_semis("10 20 30", "XYZ");
        assert_eq!(s.points.len(), 1);
        assert_eq!(s.points[0].p, Vec3::new(10.0, 20.0, 30.0));
        assert_eq!(s.points[0].code, "");
        let s = lire_semis("7 10 20 30", "MXYZ");
        assert_eq!(s.points[0].matricule, "7");
    }
}
