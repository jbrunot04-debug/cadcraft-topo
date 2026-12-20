//! Topographie : semis de points, triangulation (MNT), courbes de niveau.

pub mod semis;
pub mod tin;
pub mod courbes;

pub use semis::{ORDRES, PointTopo, Semis, lire_semis};
pub use tin::{Tin, trianguler};
pub use courbes::{Courbe, courbes_de_niveau};
