//! Topographie : semis de points, triangulation (MNT), courbes de niveau.

pub mod courbes;
pub mod semis;
pub mod tin;

pub use courbes::{Courbe, courbes_de_niveau};
pub use semis::{ORDRES, PointTopo, Semis, lire_semis};
pub use tin::{Tin, trianguler};
