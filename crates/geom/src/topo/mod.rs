//! Topographie : semis de points, triangulation (MNT), courbes de niveau.

pub mod courbes;
pub mod plan;
pub mod semis;
pub mod tin;

pub use courbes::{Courbe, MAX_NIVEAUX, courbes_de_niveau, nombre_de_niveaux};
pub use semis::{ORDRES, PointTopo, Semis, lire_semis};
pub use tin::{Tin, trianguler};
