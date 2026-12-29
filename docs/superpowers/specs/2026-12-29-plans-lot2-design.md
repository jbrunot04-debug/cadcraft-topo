# Lot 2 « cartouche et création de plans » — design court

## Intention
Produire des planches imprimables d'un plan topo en quelques commandes, comme le fait un
module de mise en page de type Covadis : choisir le format et l'échelle, poser le cadre, obtenir
une présentation habillée (fenêtre à l'échelle, cartouche rempli, nord, échelle graphique,
carroyage), gérer les indices et sortir un PDF. Validé par l'utilisateur : « lot 2 avec un
cartouche générique ; on pourra ajouter des cartouches personnalisés au choix ».

## Objectifs
1. **Fiche projet** (`PLANPROJET`) : maître d'ouvrage, commune, opération, dossier, dessinateur,
   phase, système de coordonnées, système altimétrique. Saisie une fois, stockée dans le dessin
   (définition de bloc `FICHE_PROJET`, attributs = valeurs ; si elle a été purgée, relue depuis un
   cartouche existant) et répercutée sur tous les cartouches.
2. **Cartouche générique** dessiné par CADCraft (bloc `CARTOUCHE_GENERIQUE`, 180 × 62 mm, masque
   sous le cartouche) ; **cartouche personnalisé** : n'importe quel DXF/DWG à attributs, inséré par
   son chemin ; on remplit les attributs dont l'étiquette correspond.
3. **Champs automatiques** : TITRE, ECHELLE (« 1/500 »), FORMAT, PLANCHE (« 2/5 », renumérotée à
   chaque création), DATE (jour), INDICE.
4. **PLAN** : un format (A4 à A0), une orientation, une échelle 1/E (unités du dessin = mètres), une
   rotation, un centre → cadre dans l'objet (calque `PLAN_CADRES`, numéroté) + présentation :
   mise en page sans marge en mm, bordure à 10 mm, fenêtre verrouillée à l'échelle et tournée
   comme le cadre, cartouche en bas à droite, nord orienté, échelle graphique, carroyage
   (croisillons + coordonnées sur le bord de la fenêtre).
5. **PLANSERIE** : planches successives le long d'une polyligne, avec recouvrement, chacune
   orientée selon l'axe. Les cadres numérotés dans l'objet servent de tableau d'assemblage.
6. **PLANINDICE** : nouvel indice (lettre suivante), objet, date, auteur → ligne de révision ajoutée
   à tous les cartouches (3 lignes, la plus ancienne sort).
7. **PLANPDF** : toutes les planches dans un seul PDF (via `publish`).

Chaque commande : JSON (CLI, MCP) + invites au clavier, menu Outils › Plans (libellés anglais
traduits en fr/zh, comme le lot 1).

## Non-objectifs
Légende automatique, tableau d'assemblage sur une planche à part, nomenclature, formats rouleau
hors série A, cotation automatique des points sur la planche.

## Approches
- **A. Commandes moteur qui composent les commandes existantes (retenue)** : `layout.new`,
  `pagesetup`, `mview`, `insert`, `publish` existent et sont testées ; on ajoute la géométrie de
  mise en page et l'orchestration. Peu de code, cohérent avec le reste.
- B. Gabarits DWT par format : il faudrait fournir des fichiers binaires et maintenir le
  remplissage à part ; moins souple pour l'échelle et la rotation.
- C. Script LISP : pas d'accès propre aux présentations ni aux tests.

## Choix du constructeur
- Géométrie pure (formats ISO A, pas « rond » 1-2-5, découpage d'axe, segment dans un rectangle)
  dans `cadcraft-geom` (`topo::plan`), commandes dans `cmd/plans*`.
- Pas du carroyage : le plus petit pas 1-2-5 donnant ≥ 40 mm sur le papier ; échelle graphique de
  50 à 100 mm.
- Nom des présentations : « Planche N » (titre dans le cartouche).
