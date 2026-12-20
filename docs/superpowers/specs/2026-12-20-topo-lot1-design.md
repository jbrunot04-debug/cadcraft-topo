# Fonctions topo (lot 1 « topo de base ») — design court

## Intention
Donner à CADCraft les fonctions topographiques de base qu'un géomètre / projeteur VRD utilise
au quotidien dans un module de type Covadis sur AutoCAD : import de semis, MNT, courbes de
niveau, altitude en un point. Usage personnel, dans un dépôt privé de l'utilisateur (fork de
`storytold/cadcraft`, Apache-2.0/MIT).

## Objectifs (lot 1)
1. **TOPOIMPORT** — import d'un semis de points TXT/CSV (matricule, X, Y, Z, code ; séparateur
   auto : `;` `,` tabulation, espaces ; virgule décimale tolérée si le séparateur n'est pas `,`).
   Un POINT 3D par ligne, sur le calque `TOPO_<CODE>` (ou `TOPO_POINTS` sans code), étiquettes
   TEXT matricule (`TOPO_MAT`) et altitude (`TOPO_ALT`), hauteur réglable. Rapport : lues,
   importées, ignorées (avec numéros de ligne).
2. **MNT** — triangulation de Delaunay des points sélectionnés (ou de tous les points du
   calque/espace), lignes de rupture optionnelles (polylignes 3D) respectées, longueur maximale
   d'arête pour ne pas fermer les concavités. Résultat : un maillage polyface sur le calque `MNT`.
3. **COURBES** — courbes de niveau d'un MNT : équidistance, maîtresse toutes les N courbes,
   calques `COURBES_NORMALES` / `COURBES_MAITRESSES`, polylignes avec élévation, cotes sur les
   maîtresses.
4. **ALTIMNT** — altitude interpolée sur le MNT en un point (option : écrire l'étiquette).

Chaque commande marche au menu « Topo », en ligne de commande, en CLI et en MCP (JSON).

## Non-objectifs (lots suivants)
Profils en long/travers, cubatures, bornage, codification avancée (lignes auto par code),
lissage des courbes, export LandXML.

## Contraintes
- Rust pur, aucune nouvelle dépendance ; géométrie dans `cadcraft-geom` (L0), commandes dans
  `crates/engine/src/cmd/topo*` (L4) ; `cargo xtask layers` doit rester vert.
- Pas de panic hors tests, pas d'`unsafe`, clippy `-D warnings`.
- Pas de copie de Covadis (code, textes) ; noms de commandes à nous.
- Entrées hostiles : fichiers tronqués, NaN, doublons, points colinéaires → erreurs claires.

## Approches considérées
- **A. Commandes Rust natives dans le moteur (retenue)** : même chemin que les 1000+ commandes
  existantes → menu, ligne de commande, CLI, MCP gratuits ; rapide et testable.
- B. Scripts LISP sur l'interpréteur intégré : pas de recompilation, mais lent pour une
  triangulation de dizaines de milliers de points et pas d'accès propre aux fichiers.
- C. Outil externe qui produit un DXF : simple, mais hors de l'application (pas interactif).

## Choix laissés au constructeur (calls)
- Delaunay incrémental Bowyer-Watson avec grille/« walk » ; lignes de rupture par insertion des
  sommets + densification jusqu'à ce que chaque segment soit une arête (conforming Delaunay).
- Doublons XY (< 1 mm) : on garde le premier, on compte les autres comme ignorés.
- Libellés en français directement (fork privé, pas de passage par craft-i18n).
