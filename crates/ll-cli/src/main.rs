//! LL Studio command-line interface.
//!
//! M0 commands write the LightBurn spike sheet and the mini test cut. Every
//! file is checked by the contract linter before it is written (ARCHITECTURE §4).

mod bendfit;
mod catalog;
mod coupon;
mod filaments;
mod inlay;
mod mockup;
mod sign;
mod soundwave;
mod starmap;
mod tiles;
use ll_engine::lamp;
mod mandala;
mod offcuts;
mod ornament;
mod out;
mod piece;
mod print;
mod stack;

use ll_export::svg::lint::lint;
use ll_export::svg::write::{Document, write};
use std::process::ExitCode;

const HELP: &str = "\
ll-cli — LL Studio command line

USAGE:
    ll-cli spike sheet [--out FILE]     3-part LightBurn test sheet on layers 00–03
    ll-cli test-cut mini [--out FILE]   mini calibration test cut (kerf, bridges, walls, holes, …)
    ll-cli test-cut extras [--out FILE] the full test cut's extras: pin fits, tiny holes, spikes,
                                        label sizes, glue squeeze-out, timing shapes, thickness,
                                        falloff strip, drift squares in the far corners
    ll-cli test-cut form [--out FILE]   the results sheet to fill in after a mini test cut
    ll-cli test-cut results FILE --material ID [--date YYYY-MM-DD] [--dry-run]
                                        enter the results: shows before → after and saves the
                                        material, marked tested, to your profile folder
    ll-cli test-cut bend [--out FILE]   bend panels (link 1.0/1.5/2.0 mm, both directions) + radius formers
    ll-cli test-cut inlay-pockets --kerf MM [--out FILE]
    ll-cli test-cut inlay-inserts --kerf MM [--out FILE]
                                        inlay fit ladder (gap −0.10 … +0.15 mm, each step twice);
                                        MM = that wood's kerf from the test cut, (top + bottom) / 2
    ll-cli ornament [--diameter MM] [--petals N] [--motif lens|drop] [--material ID] [--thickness MM] [--kerf MM]
                    [--min-width MM] [--min-gap MM] [--accept-notes] [--out FILE]
                                        lace ornament (rim, petals, centre and hang hole), checked
                                        and kerf-compensated; defaults: 70 mm, 12 petals, 3 mm ply
                    [--pattern lace|web|flower|rosette|islamic|voronoi|sunflower|apollonian|doyle|dotfield|kumiko|hilbert|gosper|julia|chladni|interference|shape|flow|truchet|penrose] [--bands M,M,..] [--circles N] [--doyle P,Q] [--kumiko NAME] [--julia C] [--chladni N,M[,+]] [--sources K] [--level L] [--shape EXPR [--grow MM]] [--folk lowicz|kurpie|jianzhi|picado|scherenschnitte] [--pitch MM] [--stretch X]
                    [--tiling square|hex|octagon|cairo|triangle|trihex|dodeca|dodeca-tri|rhombitri|elongated|rhombille|deltoidal|kisrhombille|triakis|snub-square|snub-hex|tetrakis|prismatic|floret|hex-triangles|rhombitri-split|dodeca-rhombitri|elongated-squares|elongated-triangles] [--seed N] [--two-colour] [--bridges grid|corners]
                    [--copies N | --names CSV] [--sheet WxH] [--spokes N] [--rings N] [--twist DEG] [--wall MM]
                    [--generations N] [--fill petals|all]
                    [--outline-svg FILE [--size MM] [--frame MM]]
                                        your own shape (largest closed shape in the file, longer
                                        side --size, default 100 mm; solid frame default 6 mm)
                    [--outline superellipse [--exponent E] | superformula [--m N --n1 X --n2 X --n3 X] | koch [--depth N]]
                                        a squircle or Gielis shape, --size across, the same way
                    [--outline rect --width MM --height MM [--corner MM]]
                                        a rectangle filled to its frame: with --pattern islamic or
                                        kumiko, a jali or kumiko screen
                                        web: rings crossed by spokes, every cell opened;
                                        defaults 16 spokes, 1 ring, 30° twist, 2.5 mm walls
                                        flower: Seed (1 ring) / Flower of Life (2+ rings);
                                        petals open, curved triangles solid unless --fill all
                                        apollonian: a circle packing, --circles round a centre
                                        one (default 3, the classic gasket), filled to 3.5 mm holes
                                        doyle: a Doyle spiral, each circle touching six, P arms one
                                        way and Q the other (default 8,13)
                                        dotfield: Poisson-disc dots a wall apart, 8 mm at the
                                        centre to 3 mm at the rim (--seed N)
                                        hilbert, gosper: a space-filling curve scored on the face,
                                        not cut (as fine as 2 mm passes allow)
                                        julia: a Julia set's escape-time web: --rings equipotentials
                                        (default 4) crossed by --spokes external rays (default 24),
                                        every cell opened, the set's own components cut from the
                                        solid centre; --julia C is a preset (rabbit, basilica,
                                        airplane, kokopelli, double-basilica, siegel, san-marco,
                                        cauliflower, dendrite) or x,y inside the Mandelbrot set
                                        chladni: a Chladni figure, the nodal lines as wood and the
                                        cells cut, loose nodal rings tied back with bars;
                                        --chladni N,M[,+] picks the plate's two modes (default
                                        2,5, subtracted; + adds them)
                                        interference: waves from --sources point sources (default
                                        3) round the centre, the crests cut down to --level
                                        (-0.9 to 0.9, default 0), loose wood tied back
                                        flow: scales in rows following the outline, staggered like
                                        brickwork (with --outline-svg: feathers along your shape);
                                        rows --pitch apart (8 mm), cells --stretch times as long
                                        along them (default 1; 0.6 gives slots across the rows,
                                        like a feather's barbs)
                                        shape: a shape you write as nested calls, in mm and
                                        degrees, cut as holes (--grow MM grows it, or shrinks it
                                        if negative): circle(r), box(w,h[,r]), polygon(n,r),
                                        star(n,outer,inner), line(x1,y1,x2,y2,w); union(..),
                                        intersect(..), subtract(a,b), smooth(k,..), ring(w,a);
                                        move(x,y,a), turn(deg,a), scale(s,a), mirror(a),
                                        polar(n,a), grid(dx,dy,a), twist(deg per 10 mm,a),
                                        fit(r,a) (drawn for a window r in radius, scaled to
                                        the piece's);
                                        waves(k,spread,wavelength), chladni(n,m). e.g.
                                        'smooth(6, polar(6, move(44,0, star(5,20,9))), circle(24))'
                                        rosette --bands, innermost first: petals, zigzag, scallop,
                                        spokes, or guilloché and spiral bands: wave, braid,
                                        loops, spiral, lattice, lissajous
    ll-cli stack [--diameter MM] [--spacers-high N] [--material ID] [--thickness MM] [--kerf MM]
                 [--min-width MM] [--min-gap MM] [--accept-notes] [--out FILE]
                                        2-layer spaced test stack on one sheet: back lace layer,
                                        front frame layer, spacers (checked hidden at 30°);
                                        defaults: 120 mm, 2 spacers per gap, 3 mm ply
    ll-cli mandala [--import FILE.svg... [--size MM] [--import-dpi 96|90|72] [--replace-frame] [--bridge]] [--osm FILE.osm [--osm-radius M] [--osm-centre LAT,LON] [--osm-title TEXT] [--osm-names main|all] [--bridge]] [--style lace|vortex|aligned|rosette|islamic|voronoi|sunflower|guilloche|apollonian|doyle|bokeh|kumiko [--kumiko NAME]|moire [--moire lines|rings|spokes|waves]|fractal [--fractal carpet|triangle]|opart|julia [--julia C]|chladni|ripple [--sources K]|shape [--shape EXPR | --folk NAME]|landscape [--sky rings|sun|moon|empty] [--faceted] [--trees firs|broadleaf|cypresses|mixed|plain | --no-trees] [--seed N]|maze|quasicrystal|reaction [--reaction coral|spots|labyrinth]|lsystem [--lsystem tree|fern|bush]|knot|tracery|deco|hyperbolic|growth|isohedral|regionfill|kolam|topo [--dem FILE.asc]] [--photo FILE.png|.jpg [--depth-planes [MODEL]] [--subject MASK.png | --subject-at U,V... [--subject-not U,V]... | --subject-auto]] [--assembly spaced|glued] [--fence [--printed-jig]] [--ring-frame [--frame-back [--printed-keyhole]] | --printed-frame [--frame-joint MM] [--frame-wall MM] [--frame-chamfer MM] [--front-wash STRIP|WIDTH | --front-ring STRIP|WIDTH [--ring-standoff MM]] [--back-wash STRIP|WIDTH]] [--combs [--layer-thickness N=MM]... [--comb-fit MM] [--crush-ribs]] [--backlit [--printed-diffuser [--diffuser-thickness MM]] [--backlight STRIP [--backlight-distance MM] [--baffles]]] [--filament-price NAME=PRICE]... [--layer-gap N=MM]... [--led-ring N=STRIP|WIDTH]... [--led-clearance MM] [--ring-grooves] [--wled-board esp32s3|esp32|esp32s2|esp32c3|esp8266] [--print-filament NAME] [--bambu-project [--bambu-profiles DIR] [--slice [BAMBU_STUDIO]]] [--through-dots] [--tabs] [--lbrn2 [TEMPLATE.lbrn2]] [--gcode [S_MAX]] [--print-layer N[=FILAMENT]]... [--relief] [--texture stipple|halftone|hatch [--texture-tone sun|rim|rings|flat]] [--sheet WxH] [--grain x|y]
                   [--finish tunnel|ombre|alternate|none] [--layers N] [--diameter MM]
                   [--outline round|rect --width MM --height MM [--corner MM] [--fill [--frame MM]]]
                   [--outline superellipse [--width MM --height MM] [--exponent E]]
                   [--outline superformula [--size MM] [--m N --n1 X --n2 X --n3 X]]
                   [--outline koch [--size MM] [--depth 1-4]]
                   [--outline-svg FILE [--size MM] [--frame MM] [--region NAME=FAMILY@LAYER]...]
                   [--spacers-high N] [--material ID] [--layer-material N=ID] [--thickness MM] [--kerf MM] [--accept-notes] [--no-offcuts] [--out-dir DIR]
                                        --import layers.svg makes the piece from your own drawing:
                                        its Inkscape layers (or its groups), or one file per layer
                                        with --import repeated, back first; true size (a px is what
                                        it is in the program that wrote the file, --import-dpi 96, 90
                                        or 72 to the inch says otherwise) or --size wide; cut lines
                                        that meet within 0.2 mm join; cut as drawn, the checks say
                                        what to fix; --replace-frame puts LL Studio's 18 mm border
                                        (6 mm on one layer) over the drawing's own edge; --bridge
                                        ties loose pieces back with bridges a wall wide.
                                        --osm map.osm makes a street map from an OpenStreetMap
                                        export: a back plate, then the roads by class, the main
                                        roads at the front, and the sea, lakes and rivers cut
                                        through the back; --osm-radius metres to the window's
                                        edge, --osm-centre LAT,LON; --osm-names scores the main
                                        roads' names along them, or all the streets'; --bridge
                                        ties long roads that lead nowhere with bars;
                                        © OpenStreetMap contributors.
                                        Otherwise a layered spaced mandala (default 7 layers, 260 mm): a Flower
                                        of Life back, web layers with growing windows in front
                                        (vortex: hexagon frames turning 6° per layer;
                                        aligned: straight spokes shared by every layer, for gluing;
                                        rosette: banded rosettes, motifs changing layer to layer;
                                        guilloche: the same with wave, braid, loops, spiral and
                                        lattice bands;
                                        apollonian: a circle-packing gasket at the back, packings
                                        round growing windows in front;
                                        doyle: one Doyle spiral on every layer, its circles
                                        smaller on each layer back: bowls stepping down;
                                        bokeh: discs large and small, like lights out of focus,
                                        larger toward the front;
                                        opart: two checkerboards swollen by a bulge, the front
                                        opening the even squares and the back the odd (2 layers);
                                        fractal: a Sierpinski carpet or triangle, as fine as the wood
                                        allows in front and coarser on each layer back, so the
                                        larger a hole, the deeper it goes;
                                        julia: a tunnel down onto a Julia set, each window a level
                                        of its escape-time potential, the back cutting the set's
                                        own components (--julia C: a preset, as for the ornament,
                                        or x,y inside the Mandelbrot set; default rabbit);
                                        chladni: a Chladni figure on every layer, the nodal lines
                                        as wood, coarse at the front and finer behind;
                                        ripple: waves from --sources point sources (default 6),
                                        every layer cutting the crests to its own level, 0 at the
                                        front to 0.6 at the back, so the holes nest;
                                        shape: a shape of your own (--shape EXPR, as for the
                                        ornament) on every layer, each window grown 5 mm more
                                        than the one behind, the back cutting it shrunk by 5;
                                        reaction: a Turing pattern grown by reaction–diffusion
                                        (--reaction coral, spots or labyrinth), cut at levels
                                        opening wider toward the front;
                                        lsystem: wreaths of plants grown by L-system rules
                                        (--lsystem tree, fern or bush) rooted on the rim,
                                        reaching deepest at the back, on a backer;
                                        knot: Celtic interlace, a Turk's-head knot on every
                                        layer (one strand, over and under scored on the face),
                                        open in the middle wider toward the front;
                                        tracery: a Gothic rose window, pointed lancets round a
                                        foiled light, the bold ones in front and the tracery
                                        that divides them set back inside, on a backer;
                                        deco: an art deco sunburst, long rays and zigzagged
                                        short ones round a sun, each layer a step inside the
                                        one in front, on a backer;
                                        hyperbolic: a {p, q} tiling of the Poincaré disc, the
                                        tiles shrinking into the rim, each ring of them at a
                                        depth of its own;
                                        growth: leaf veins grown in from the rim (space
                                        colonisation), tapered and closed into loops;
                                        isohedral: a tessellation of one bent tile (p6), each
                                        copy of it at a depth of its own;
                                        regionfill: region fills, strings parting the piece
                                        into regions, each with its own small pattern (orbs,
                                        stripes, scales, honeycomb, waves, diamonds, bricks,
                                        checks) on a layer of its own, coarse in front;
                                        kolam: single-line kolams woven round diamond grids of
                                        dots (mirror curves), few dots in front, more behind;
                                        topo: a glued topographic relief of a seeded island,
                                        each layer the land above its contour (islands rest on
                                        the layer below), each scored where the next goes;
                                        --photo cuts a photo's light and shade (PNG or JPEG): bright
                                        parts stand in front, shadows go deep, each layer
                                        opening an equal share more of the dark parts;
                                        --subject MASK (white the subject, the same picture's
                                        shape) brings the subject forward and sets the
                                        background back; --subject-at U,V picks it instead
                                        with a click (0–1 across and down; repeat to add,
                                        --subject-not U,V to take away), --subject-auto
                                        with the model's first guess, the middle of what's
                                        nearest (MobileSAM, which comes with the install);
                                        --depth-planes lays the photo out by depth instead: the
                                        nearest share of the picture on the front layer, each
                                        layer behind it the next share back, light and shade
                                        breaking each plane's edge (Depth Anything V2 Small,
                                        which comes with the install; give MODEL to use
                                        another copy of its file);
                                        --dem cuts real ground instead, from an elevation grid
                                        (ESRI ASCII .asc, as elevation downloads come), its
                                        shorter side across the window;
                                        quasicrystal: a ten-pointed star of rhombs in a tiling
                                        that never repeats (de Bruijn), each ring of them open
                                        down to a layer of its own;
                                        maze: theta mazes (rings of cells round an open centre,
                                        one way through), coarse in front of fine, on a backer;
                                        landscape: a scene, a plain sky at the back and ridges in
                                        front under seeded skylines (--seed N), peaked mountains
                                        far off, rolling hills near, each showing about as much
                                        as the next, leaning left and right in
                                        turn and dipping at a focal point; --faceted for
                                        straight-sided ridges; a sun sets there behind the
                                        farthest ridge, with rings round it, one for every three
                                        layers; --sky sun for the sun alone, moon for a crescent
                                        and stars, empty for neither; trees, rocks and a cabin on
                                        the nearest ridges and birds by day (--trees firs,
                                        forest, broadleaf, cypresses, mixed or plain;
                                        --no-trees for none of it);
                                        round or --outline rect; --backlit lights up what's in
                                        the sky, or the whole of an empty one;
                                        moire: 2–4 gratings, each offset from the one behind (lines
                                        turned 4°, rings off-centre, spokes 3 more, waves a quarter
                                        wave on), so they beat
                                        into fringes that move as you do;
                                        kumiko: a lattice pattern on the front, its frame alone on
                                        the layers behind (asanoha, goma, mitsukude, kikko, kagome,
                                        mitsuba, triangle, square, yotsude, octagon, shippo);
                                        islamic: Hankin star lace, the tiling changing per layer;
                                        voronoi: organic cells, finer toward the front);
                                        one file per 12″ sheet, front layer first, plus spacers;
                                        glued: no spacers, 2 registration pin holes per layer,
                                        glue zones; --fence adds an 8 mm ring around each layer
                                        (--printed-jig: 2 printed corners where it needs corner
                                        locators, jig.3mf);
                                        --ring-frame cuts a frame that stays on the piece (a ring
                                        around every layer, plain rings to the stack's depth, a lip;
                                        --frame-back adds a back panel and keyhole hanger plates,
                                        --printed-keyhole a printed PETG insert in their place);
                                        --printed-frame prints the frame instead: in one piece up
                                        to 229 mm, bigger round or rectangular ones in pieces with
                                        half-lap joints (--frame-joint 0.15 as read off
                                        print-coupon --joints); --frame-wall 12 makes its walls
                                        12 mm thick instead of 8 (6 to 20); --frame-chamfer 1
                                        bevels its front face's outer edge 1 mm at 45° (0.4 to 3);
                                        --front-ring STRIP lays a ring of strip flat in a channel
                                        in the walls round the front layer, facing forward behind
                                        a printed white band (ring_band.3mf), widening the walls;
                                        --combs: 4 printed edge combs hold the layers by their rims
                                        instead of spacers (combs.3mf + comb.stl for the printer;
                                        --layer-thickness 3=3.2 fits a slot to a measured sheet,
                                        --comb-fit 0.1 sets the clearance read off print-coupon,
                                        --crush-ribs widens each slot 0.3 mm and adds a 0.3 mm rib
                                        to each wall, for sheets that vary; with --printed-frame
                                        the combs stand in notches in its walls, open at the
                                        front where its lip holds the front layer: no glue);
                                        --layer-gap 1=12 sets one gap's depth (1 = between the back
                                        two layers); --led-ring 1=ws2812b-60 (or all=cob-8mm) puts a
                                        ring of LEDs in a gap and makes it deep enough for the strip
                                        (`ll-cli led-strips` lists them; or N=12.5mm, a strip's width),
                                        --led-clearance 2 leaves 2 mm either side instead of 1;
                                        --ring-grooves cuts a groove in a printed frame's wall for
                                        each ring's strip to press into, flush with the wall;
                                        --print-filament prints the combs, frame and jig corners in
                                        another Bambu filament (`ll-cli filaments` lists them);
                                        --bambu-project writes each 3MF as a Bambu Studio project
                                        for the X2D, its settings read from your Bambu Studio's
                                        presets (--bambu-profiles: the folder holding BBL.json, if
                                        not where Bambu Studio keeps them);
                                        --slice has your Bambu Studio slice each project and reports
                                        its print time and filament per plate (give the program's
                                        path if it isn't where Bambu Studio is usually installed);
                                        --filament-price \"Bambu PLA Basic=19.99\" prices a filament
                                        line per kg (or one colour, by its full name), so the BOM's
                                        filament lines give the cost; repeat it for each line;
                                        --backlit leaves out the back layer for a diffuser and light
                                        behind (spacers for the diffuser; says how much light passes;
                                        --printed-diffuser prints it in white where it fits the bed,
                                        --diffuser-thickness 0.6 as picked off print-coupon
                                        --diffuser; default 0.8; --backlight btf-ws2812b-eco-60-ip30
                                        adds a light board behind the diffuser, strip runs clipped
                                        to the piece's shape and scored on it, light_board.svg;
                                        --baffles adds an egg-crate of slats between its LEDs,
                                        baffles_N.svg, for a crisp pixel look);
                                        LED rings or a light board also write wled/ (WLED presets,
                                        settings, depth map, studio project); --wled-board names
                                        the ESP it runs on (default esp32s3) for its limits;
                                        --through-dots cuts a ring of small holes through every
                                        layer's rim, lined up, so backlight shines through the rim;
                                        --tabs holds each layer behind the front in its sheet;
                                        --print-layer prints layer N (1 = back, or front) as a
                                        plate as thick as the wood, in FILAMENT (default PLA Basic
                                        Jade White), instead of cutting it: a mixed stack;
                                        --lbrn2 also writes each sheet as a LightBurn project
                                        (layers 00–03 with speed, power and passes), from your
                                        saved template's settings if you give one;
                                        --gcode also writes each sheet as GRBL G-code (laser
                                        off on every travel, dynamic power M4, powers as a
                                        share of S_MAX, your $30, default 1000; seed settings:
                                        dry-run it at power 0 first);
                                        --relief also writes relief.3mf: the layers printed as
                                        one solid face up, a band of colour per layer (each band
                                        filled under the layers in front, so nothing overhangs;
                                        one filament change per layer), if it fits the bed;
                                        --texture engraves the back layer where the layers in
                                        front let it show: stipple (dots), halftone (a dot grid
                                        sized by tone) or hatch (lines along a flow), dark where
                                        --texture-tone says (sun, rim, rings or flat);
                                        superellipse: |x|^E + |y|^E = 1 filling width × height
                                        (E 2–12, default 4, a squircle); superformula: Gielis's
                                        shape, whole m (default 8 3 4 4, a wavy flower; try 6 4 6 6
                                        or 12 15 20 3), longer side --size (default 240 mm); both
                                        cut as your own shape, the pattern inside --frame (18–40 mm);
                                        koch: a Koch snowflake (depth 1–4, default 3), spikes rounded
                                        --fill carries the pattern to a rectangle's frame (--frame
                                        18–40 mm, default 18) instead of its inscribed circle;
                                        --outline-svg cuts it in your own shape (largest closed
                                        shape in the file, longer side --size, default 200 mm);
                                        spacers and fence arcs go into saved offcuts of the same
                                        material first, and what the sheets leave is saved
                                        (--no-offcuts: neither)
                                        --region gives a tagged shape in the SVG (an id, or its
                                        group's) its own lace on one layer (1 = back, or front),
                                        a window on the layers in front and the base pattern
                                        behind; FAMILY solid leaves it whole (an eye)
                                        --layer-material N=ID (N a layer number, 1 = back, or
                                        `front`) cuts that layer from another wood: drawn and
                                        checked for what that wood can hold, on its own sheets
                                        with that wood's kerf, speed and passes
    ll-cli inlay --svg FILE [--size MM] [--board WxH [--corner MM] | --board-round MM]
                 [--ground ID] [--insert ID] [--gap MM] [--backer] [--thickness MM]
                 [--insert-thickness MM] [--insert-sheet WxH] [--out-dir DIR]
                                        inlay: the SVG's shapes (longer side --size, default 60 mm)
                                        as through-pockets in the ground board (default basswood,
                                        100 × 100 mm) and mirrored inserts (default walnut); --gap
                                        is your per-side gap from the T8c ladder (default 0)
    ll-cli mockup [--project FILE | mandala options] [--out FILE.png|.glb] [--size WxH] [--yaw DEG]
                  [--pitch DEG] [--explode 0-1] [--stain tunnel|ombre|alternate|none] [--halo 0-1]
                  [--no-wall | --transparent] [--night] [--supersample N]
                                        a PNG mock-up of the assembled piece (1600 × 1200 px, up to
                                        8192 a side): every part at its true depth, wood-toned, soft
                                        shadows on the wall behind, smoke stain by the cuts (--halo
                                        0 for masked work; default 0.5), contact shading where
                                        layers meet; --transparent for no wall or background
                                        (needs a GPU, or lavapipe on Linux); --out FILE.glb writes
                                        a 3D model instead (flat colours, charred edges; no GPU);
                                        --night turns the room down and the LEDs on: rings light
                                        the layers behind them, a light board its diffuser
    ll-cli led-strips [WORDS]           the LED strip presets for rings of LEDs in a piece's gaps,
                                        those whose names hold every word (e.g. `led-strips btf eco`)
    ll-cli filaments [--bambu-profiles DIR] [WORDS]
                                        Bambu's filament colours, from your Bambu Studio, those
                                        whose names hold every word (e.g. `filaments basic white`)
    ll-cli print-coupon [--thickness MM] [--diffuser | --diffuser-distance [--strip ID] | --hardware | --bond | --joints] [--out-dir DIR]
                                        the print fit coupon: 11 ply slots, the ply's thickness
                                        −0.1 to +0.4 mm, numbered in hundredths; print it, try a
                                        ply scrap in each, and give the snuggest to --comb-fit;
                                        --diffuser: 4 white squares 0.4–1.2 mm (1–4 holes) to hold
                                        up to the light; --hardware: magnet pockets (6x3, 8x3,
                                        10x2), M3 heat-set insert holes and 1.75 mm pin holes;
                                        --bond: PLA and PETG tabs fused, interlocked and
                                        dovetailed, to pull apart by hand; --joints: split frame
                                        half-laps at 0.10–0.30 mm clearance, with pin holes;
                                        --diffuser-distance: a holder over your strip (--strip,
                                        default btf-ws2812b-eco-60-ip30) holding white chips 5–25
                                        mm above its LEDs, to pick --backlight-distance and
                                        --ring-standoff
    ll-cli sign --text WORDS [--height MM] [--style cut|engrave] [--sheet WxH] [--material ID] [--out FILE]
                                        words on a plate with two hang holes: letters cut through
                                        as stencils (bridges hold each counter), capitals 40 mm,
                                        or engraved
    ll-cli starmap --catalog FILE --date YYYY-MM-DD [--time HH:MM] --tz ZONE --lat DEG --lon DEG
                [--diameter MM] [--rim MM] [--mag M] [--max-hole MM] [--min-hole MM] [--moon] [--lace-rim] [--label TEXT]
                [--material ID] [--out FILE]
                                        the sky over a place at a moment (200 mm): stars brighter
                                        than --mag (5) as holes by magnitude, fainter ones engraved;
                                        FILE is the Yale Bright Star Catalogue (VizieR V/50 `catalog`)
    ll-cli soundwave --audio FILE [--from S] [--to S] [--layout linear|radial]
                [--size WxH | --diameter MM [--ring MM]] [--bars N] [--gamma G] [--qr LINK]
                [--material ID] [--thickness MM] [--out FILE]
                                        a sound wave from a voice memo or song (M4A, Opus, MP3,
                                        WAV): bars on a baseline with hang holes (200 × 60 mm), or
                                        round a ring (--layout radial, 120 mm), cut in one piece
    ll-cli lamp [--diameter MM] [--top-diameter MM | --sides N [--fold-radius MM]
                [--window-svg FILE [--window-size MM]]] [--mount uno|harp|pendant|puck[:MM]] [--seam strips|fingers] [--accept-flexure-risk] [--height MM] [--link MM] [--bulb A19|A21|G25|G30|G40|MM]
                [--socket-hole MM] [--material ID] [--thickness MM] [--sheet WxH] [--out-dir DIR]
                [--mockup FILE.png [--day] [--clear-bulb]]
                                        a cylinder (or, with --top-diameter, a frustum) lamp
                                        shade (default 200 × 180 mm): flexure
                                        panels that bend round it, top and bottom rings (one with
                                        the mount's spider), seam strips; refuses a shade closer
                                        than 40 mm to the bulb; --mockup renders it assembled at
                                        night, its bulb throwing the light through it onto the
                                        wall, ceiling and table (--day: by daylight;
                                        --clear-bulb: a filament bulb's sharper shadows, where a
                                        frosted bulb's glow blurs them)
    ll-cli tiles [--tiling kites|rhombs|hats|spectres] [--straight] [--shape circle|square]
                 [--size MM] [--edge MM] [--border MM] [--whole] [--arcs] [--two-woods]
                 [--material ID] [--thickness MM] [--sheet WxH] [--out-dir DIR]
                 [--puzzle [--spares N] [--gap MM] [--clearance MM] [--no-tray] [--box]]
                                        a wall-art panel of tiles that never repeat (Penrose's
                                        kites and darts or rhombs; hats, one shape and its
                                        mirror image; or spectres, one shape never mirrored,
                                        its sides bent into S curves, --straight to leave them
                                        straight), 280 mm across by default, tiles with a
                                        --edge long edge (40 mm; hats 20 mm; a spectre's side,
                                        12 mm): the tiling fills the frame to its border
                                        (--whole: whole tiles only), every edge cut once for the
                                        tiles either side, and a back board with their places
                                        scored; --two-woods cuts it twice to swap the darts
                                        (thin rhombs, mirrored hats, turned spectres); --arcs
                                        scores the matching arcs, curves running across the
                                        Penrose tiles; --puzzle: the tiles cut apart to lay
                                        by hand, --spares more of each kind (default 2), nested
                                        as their own lattices --gap apart (2 mm), a tray (a ring
                                        whose opening is the solution grown by --clearance, 0.5
                                        mm, on a base; --no-tray for none) engraved NOT A TOY ·
                                        14+, and a solution card to print; --box adds a
                                        finger-jointed box with a lid to keep the set in
    ll-cli offcuts [clear | drop ID]    the saved offcuts (leftover sheet areas), or forget them
    ll-cli time-calibrate --estimated MIN --actual MIN [--machine ID]
                                        after timing a sheet: corrects every cutting-time estimate
                                        for that laser (saved to your profile folder)
    ll-cli profiles                     list the machine, material and stock profiles
    ll-cli profiles copy ID             copy one into your profile folder to edit (test-cut results)
    ll-cli --version | --help

Kerf, minimum width and minimum gap come from --material (default ply-3mm-20w);
--kerf, --min-width and --min-gap override it for one run. On solid wood, walls that
bridge across the grain must be wider (the material's grain factor); --grain x|y says
which way the grain runs on the bed (x = left-right, the default). mandala --sheet WxH
sets the sheet or board size in mm (default 304.8x304.8). --software (on ornament, stack
and mandala) writes files for lightburn (default), k40 (K40 Whisperer: outlines merged into
red), lasergrbl or xcs (one SVG per operation, NAME_1-score.svg … in run order) or
glowforge (colours are the steps); the notes say how to run them.

In LightBurn: turn optimisation off and set kerf offset 0 on every layer.
";

fn write_checked(doc: &Document, path: &str) -> ExitCode {
    let svg = write(doc);
    let problems = lint(&svg);
    if !problems.is_empty() {
        for p in &problems {
            out::err_line(&format!("internal error, file not written: {p}"));
        }
        return ExitCode::FAILURE;
    }
    match out::write_file(path, &svg) {
        Ok(()) => out::line(&format!("wrote {path}")),
        Err(e) => {
            out::err_line(&format!("couldn't write {path}: {e}"));
            ExitCode::FAILURE
        }
    }
}

/// Parses `lamp` options: the shade, the output folder, and a mock-up to
/// render.
fn lamp_options(args: &[String]) -> Result<(lamp::Lamp, String, Option<mockup::LampShot>), String> {
    let mut rules = piece::Rules::default();
    let mut l = lamp::Lamp {
        diameter: 200_000,
        top: None,
        sides: None,
        fold: 20_000,
        window: None,
        mount: lamp::Mount::Uno,
        height: 180_000,
        thickness: 3_000,
        link: 1_500,
        bulb: 60_000,
        socket_hole: None,
        sheet: (304_800, 304_800),
        kerf: (0, 0),
        stock: lamp::Stock::default(),
        fingers: false,
    };
    let mut dir = ".".to_owned();
    let (mut shot, mut day, mut clear) = (None, false, false);
    let mut i = 0;
    while i < args.len() {
        let (name, val) = (args[i].as_str(), args.get(i + 1));
        match name {
            "--mockup" => shot = Some(val.ok_or("--mockup needs a .png file")?.clone()),
            "--day" => {
                day = true;
                i += 1;
                continue;
            }
            "--clear-bulb" => {
                clear = true;
                i += 1;
                continue;
            }
            "--diameter" => l.diameter = piece::um(val, name)?,
            "--top-diameter" => l.top = Some(piece::um(val, name)?),
            "--sides" => {
                l.sides = Some(
                    val.and_then(|v| v.parse().ok())
                        .ok_or("--sides needs a number of sides")?,
                );
            }
            "--fold-radius" => l.fold = piece::um(val, name)?,
            "--window-svg" => {
                let f = val.ok_or("--window-svg needs a file")?;
                let text = out::read_file(f).map_err(|e| format!("couldn't read {f}: {e}"))?;
                // Imported at 100 mm; rescaled to the flat.
                let m = ll_io::svg_import::motif(&text, 100_000).map_err(|e| e.to_string())?;
                let size = l.window.take().map_or(0, |w| w.1);
                l.window = Some((m, size));
            }
            "--pendant" => {
                l.mount = lamp::Mount::Pendant;
                i += 1;
                continue;
            }
            "--seam" => {
                l.fingers = match val.map(String::as_str) {
                    Some("fingers") => true,
                    Some("strips") => false,
                    _ => return Err("--seam is strips or fingers".to_owned()),
                };
            }
            "--accept-flexure-risk" => {
                l.stock.accepted = true;
                i += 1;
                continue;
            }
            "--mount" => {
                l.mount = val
                    .and_then(|v| lamp::Mount::parse(v))
                    .ok_or("--mount is uno, harp, pendant or puck[:MM]")?;
            }
            "--window-size" => {
                let size = piece::um(val, name)?;
                match &mut l.window {
                    Some(w) => w.1 = size,
                    None => l.window = Some((Vec::new(), size)),
                }
            }
            "--height" => l.height = piece::um(val, name)?,
            "--thickness" => l.thickness = piece::um(val, name)?,
            "--link" => l.link = piece::um(val, name)?,
            "--bulb" => {
                l.bulb = val
                    .and_then(|v| lamp::bulb(v))
                    .ok_or("--bulb is A19, A21, G25, G30, G40 or a diameter in mm")?;
            }
            "--socket-hole" => l.socket_hole = Some(piece::um(val, name)?),
            "--sheet" => l.sheet = mandala::sheet(val)?,
            "--material" => rules.material = val.ok_or("--material needs an id")?.clone(),
            "--out-dir" => dir = val.ok_or("--out-dir needs a folder")?.clone(),
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    if l.window.as_ref().is_some_and(|w| w.0.is_empty()) {
        return Err("--window-size needs --window-svg".to_owned());
    }
    if l.window.is_some() && l.sides.is_none() {
        return Err("windows go in a prism's flats: add --sides N".to_owned());
    }
    let p = rules.profiles(l.thickness)?;
    let m = rules.material()?;
    let diode = catalog::get()?
        .profiles
        .machine(&m.machine)
        .is_some_and(|mp| mp.source == ll_model::profiles::LaserSource::BlueDiode);
    l.stock = lamp::Stock {
        accepted: l.stock.accepted,
        ..lamp::Stock::of(&m, diode)
    };
    let k = p.kerf();
    l.kerf = ((k.release.0 + k.release.1) / 2, (k.inner.0 + k.inner.1) / 2);
    if (day || clear) && shot.is_none() {
        return Err("--day and --clear-bulb go with --mockup".to_owned());
    }
    let shot = shot.map(|out| mockup::LampShot {
        out,
        night: !day,
        clear,
        size: [1_600, 1_200],
        supersample: 2,
        wood: format!("{} {}", m.id, m.name),
    });
    Ok((l, dir, shot))
}

/// Writes `doc` at `path` as `software` wants it: one file, or (LaserGRBL,
/// XCS) one per operation, `NAME_1-score.svg`, `NAME_2-holes.svg`, ….
fn write_for(doc: &Document, path: &str, software: ll_model::profiles::LaserSoftware) -> ExitCode {
    let stem = path.strip_suffix(".svg").unwrap_or(path);
    for (suffix, d) in ll_export::adapter::files(doc, software) {
        let p = if suffix.is_empty() {
            path.to_owned()
        } else {
            format!("{stem}_{suffix}.svg")
        };
        let code = write_checked(&d, &p);
        if code != ExitCode::SUCCESS {
            return code;
        }
    }
    ExitCode::SUCCESS
}

fn out_path(args: &[String], default: &str) -> Result<String, String> {
    match args {
        [] => Ok(default.to_owned()),
        [flag, path] if flag == "--out" => Ok(path.clone()),
        _ => Err("expected `--out FILE` or nothing".to_owned()),
    }
}

/// `--kerf MM [--out FILE]` → (kerf µm, path).
fn kerf_and_path(args: &[String], default: &str) -> Result<(i32, String), String> {
    let (kerf, rest) =
        match args {
            [flag, k, rest @ ..] if flag == "--kerf" => (k, rest),
            _ => return Err(
                "`--kerf MM` is required: this wood's kerf from the test cut, (top + bottom) / 2"
                    .to_owned(),
            ),
        };
    let um = ll_model::units::Um::parse_mm(kerf)
        .map_err(|e| e.to_string())?
        .get();
    if !(1..=1_000).contains(&um) {
        return Err(format!("kerf {kerf} mm is outside 0.001–1 mm"));
    }
    Ok((um, out_path(rest, default)?))
}

fn material_line(rules: &piece::Rules) -> Result<(), String> {
    out::line(&rules.describe_material()?);
    Ok(())
}

fn profiles() -> ExitCode {
    let cat = match catalog::get() {
        Ok(c) => c,
        Err(e) => {
            out::err_line(&format!("error: {e}"));
            return ExitCode::FAILURE;
        }
    };
    let b = &cat.profiles;
    match &cat.dir {
        Some(d) => out::line(&format!(
            "Your profiles: {} (* = yours, replacing or adding to the built-ins)",
            d.display()
        )),
        None => out::line("Your profiles: no folder found (set LL_STUDIO_PROFILES)"),
    };
    for p in &cat.problems {
        out::line(&format!("  skipped {}: {}", p.path.display(), p.why));
    }
    let mine = |id: &str| if cat.user_ids.contains(id) { "*" } else { " " };
    let mm = ll_export::svg::write::mm;
    out::line("Machines:");
    for m in &b.machines {
        out::line(&format!(
            " {}{:<22} {} (bed {} × {} mm)",
            mine(&m.id),
            m.id,
            m.name,
            mm(m.bed_w.get()),
            mm(m.bed_h.get())
        ));
    }
    out::line(
        "Materials (kerf top/bottom, min width / gap, passes; ~ = seed, not yet calibrated):",
    );
    for m in &b.materials {
        let k = m.kerf.inner.x;
        let mark = match m.calibration {
            ll_model::profiles::Calibration::Estimated => "~",
            ll_model::profiles::Calibration::Tested(_) => " ",
        };
        out::line(&format!(
            " {}{:<22}{mark} {}{} — kerf {}/{} mm, w {} / g {} mm, {}{}",
            mine(&m.id),
            m.id,
            m.name,
            // The same wood has settings for each laser.
            if m.machine == ll_export::builtins::DEFAULT_MACHINE {
                String::new()
            } else {
                format!(" ({})", m.machine)
            },
            mm(k.top.get()),
            mm(k.bottom.get()),
            mm(m.min_width.get()),
            mm(m.min_gap.get()),
            ll_model::words::count(m.passes, "pass"),
            if m.sensitiser { ", sensitiser" } else { "" }
        ));
    }
    out::line("Stock:");
    for s in &b.stocks {
        out::line(&format!(
            " {}{:<22} {} ({} × {} × {} mm, {})",
            mine(&s.id),
            s.id,
            s.label,
            mm(s.width.get()),
            mm(s.height.get()),
            mm(s.thickness.get()),
            s.material
        ));
    }
    ExitCode::SUCCESS
}

/// Copies a profile (built-in or yours) into your folder to edit, e.g. to
/// enter test-cut results.
fn copy_profile(id: &str) -> ExitCode {
    let cat = match catalog::get() {
        Ok(c) => c,
        Err(e) => {
            out::err_line(&format!("error: {e}"));
            return ExitCode::FAILURE;
        }
    };
    let Some(dir) = &cat.dir else {
        out::err_line("no profile folder found: set LL_STUDIO_PROFILES to a folder");
        return ExitCode::FAILURE;
    };
    let b = &cat.profiles;
    let saved = if let Some(m) = b.material(id) {
        ll_io::user_profiles::save(dir, m)
    } else if let Some(m) = b.machine(id) {
        ll_io::user_profiles::save(dir, m)
    } else if let Some(s) = b.stock(id) {
        ll_io::user_profiles::save(dir, s)
    } else {
        out::err_line(&format!("no profile `{id}`; `ll-cli profiles` lists them"));
        return ExitCode::from(2);
    };
    match saved {
        Ok(path) => {
            out::line(&format!("wrote {}", path.display()));
            out::line("Edit it with any text editor: lengths are in µm (0.17 mm = 170).");
            out::line(
                "After a test cut, enter the measured values and set calibration: Tested(\"YYYY-MM-DD\").",
            )
        }
        Err(e) => {
            out::err_line(&format!("couldn't save: {e}"));
            ExitCode::FAILURE
        }
    }
}

fn time_calibrate(rest: &[String]) -> ExitCode {
    let (mut est, mut act, mut machine) = (None, None, None);
    let mut i = 0;
    while i < rest.len() {
        let v = rest.get(i + 1);
        match rest[i].as_str() {
            "--estimated" => est = v.and_then(|x| x.parse::<f64>().ok()),
            "--actual" => act = v.and_then(|x| x.parse::<f64>().ok()),
            "--machine" => machine = v.cloned(),
            other => {
                out::err_line(&format!("unknown option `{other}`; try --help"));
                return ExitCode::from(2);
            }
        }
        i += 2;
    }
    let (Some(est), Some(act)) = (est, act) else {
        out::err_line(
            "usage: ll-cli time-calibrate --estimated MIN --actual MIN [--machine ID]; try --help",
        );
        return ExitCode::from(2);
    };
    let cat = match catalog::get() {
        Ok(c) => c,
        Err(e) => {
            out::err_line(&format!("error: {e}"));
            return ExitCode::FAILURE;
        }
    };
    let id = machine.unwrap_or_else(|| ll_export::builtins::DEFAULT_MACHINE.to_owned());
    let Some(m) = cat.profiles.machine(&id) else {
        out::err_line(&format!("no laser `{id}`; `ll-cli profiles` lists them"));
        return ExitCode::from(2);
    };
    let Some(f) = ll_export::time::recalibrate(m.time_factor_milli, est, act) else {
        out::err_line("--estimated and --actual must both be more than 0 minutes");
        return ExitCode::from(2);
    };
    let mut m = m.clone();
    let old = m.time_factor_milli;
    m.time_factor_milli = f;
    out::line(&format!(
        "{}: time estimates × {:.2} (was × {:.2})",
        m.name,
        f64::from(f) / 1000.0,
        f64::from(old) / 1000.0
    ));
    let Some(dir) = &cat.dir else {
        out::err_line("no profile folder found: set LL_STUDIO_PROFILES to a folder");
        return ExitCode::FAILURE;
    };
    match ll_io::user_profiles::save(dir, &m) {
        Ok(path) => out::line(&format!("saved {}", path.display())),
        Err(e) => {
            out::err_line(&format!("couldn't save: {e}"));
            ExitCode::FAILURE
        }
    }
}

fn test_results(rest: &[String]) -> ExitCode {
    let (mut file, mut material, mut date, mut dry) = (None, None, None, false);
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--material" => {
                material = rest.get(i + 1).cloned();
                i += 2;
            }
            "--date" => {
                date = rest.get(i + 1).cloned();
                i += 2;
            }
            "--dry-run" => {
                dry = true;
                i += 1;
            }
            f if file.is_none() && !f.starts_with("--") => {
                file = Some(f.to_owned());
                i += 1;
            }
            other => {
                out::err_line(&format!("unknown option `{other}`; try --help"));
                return ExitCode::from(2);
            }
        }
    }
    let (Some(file), Some(material)) = (file, material) else {
        out::err_line("usage: ll-cli test-cut results FILE --material ID; try --help");
        return ExitCode::from(2);
    };
    let text = match out::read_file(&file) {
        Ok(t) => t,
        Err(e) => {
            out::err_line(&format!("couldn't read {file}: {e}"));
            return ExitCode::FAILURE;
        }
    };
    let readings = match ll_model::calibration::sheet::parse(&text) {
        Ok(r) => r,
        Err(problems) => {
            for p in problems {
                out::err_line(&format!("{file}: {p}"));
            }
            return ExitCode::FAILURE;
        }
    };
    let cat = match catalog::get() {
        Ok(c) => c,
        Err(e) => {
            out::err_line(&format!("error: {e}"));
            return ExitCode::FAILURE;
        }
    };
    let Some(profile) = cat.profiles.material(&material) else {
        out::err_line(&format!(
            "no material `{material}`; `ll-cli profiles` lists them"
        ));
        return ExitCode::from(2);
    };
    let date = date.unwrap_or_else(out::today);
    let applied = match ll_model::calibration::apply(profile, &readings, &date) {
        Ok(a) => a,
        Err(problems) => {
            for p in problems {
                out::err_line(&p);
            }
            out::err_line("Nothing saved.");
            return ExitCode::FAILURE;
        }
    };
    out::line(&format!("{} (tested {date}):", applied.profile.name));
    for c in &applied.changes {
        out::line(&format!("  {c}"));
    }
    for n in &applied.notes {
        out::line(&format!("note: {n}"));
    }
    if dry {
        return out::line("Dry run: nothing saved.");
    }
    let Some(dir) = &cat.dir else {
        out::err_line("no profile folder found: set LL_STUDIO_PROFILES to a folder");
        return ExitCode::FAILURE;
    };
    match ll_io::user_profiles::save(dir, &applied.profile) {
        Ok(path) => out::line(&format!(
            "saved {} (it replaces the built-in values from now on; delete the file to go back)",
            path.display()
        )),
        Err(e) => {
            out::err_line(&format!("couldn't save: {e}"));
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> ExitCode {
    let usage = |msg: &str| {
        out::err_line(&format!("{msg}; try --help"));
        ExitCode::from(2)
    };
    match args {
        [] => out::line(HELP.trim_end()),
        [a] if a == "--help" || a == "-h" => out::line(HELP.trim_end()),
        [a] if a == "--version" || a == "-V" => {
            out::line(&format!("ll-cli {}", env!("CARGO_PKG_VERSION")))
        }
        [a, b, rest @ ..] if a == "spike" && b == "sheet" => {
            match out_path(rest, "ll-spike-sheet.svg") {
                Ok(path) => write_checked(&ll_export::testcut::spike_sheet(), &path),
                Err(e) => usage(&e),
            }
        }
        [a, b, rest @ ..] if a == "test-cut" && b == "mini" => {
            match out_path(rest, "ll-test-cut-mini.svg") {
                Ok(path) => {
                    let (doc, key) = ll_export::testcut::test_cut_mini();
                    let code = write_checked(&doc, &path);
                    if code == ExitCode::SUCCESS {
                        out::line(
                            "Cut it twice: piece A with the grain left ↔ right, piece B turned 90°.",
                        );
                        out::line("What to measure:");
                        for k in key {
                            out::line(&format!("  {} — {}", k.what, k.measure));
                        }
                    }
                    code
                }
                Err(e) => usage(&e),
            }
        }
        [a, b, rest @ ..] if a == "test-cut" && b == "extras" => {
            match out_path(rest, "ll-test-cut-extras.svg") {
                Ok(path) => {
                    let (doc, key) = coupon::extras();
                    let code = write_checked(&doc, &path);
                    if code == ExitCode::SUCCESS {
                        out::line(
                            "The full test cut's extras, after the mini: on a 300 × 300 mm sheet of the same wood, square on the bed's corner.",
                        );
                        out::line("What to measure:");
                        for k in key {
                            out::line(&format!("  {} — {}", k.what, k.measure));
                        }
                    }
                    code
                }
                Err(e) => usage(&e),
            }
        }
        [a, b, rest @ ..] if a == "test-cut" && b == "form" => {
            match out_path(rest, "ll-test-cut-results.txt") {
                Ok(path) => match out::write_file(&path, ll_model::calibration::sheet::FORM) {
                    Ok(()) => out::line(&format!(
                        "wrote {path}: fill it in, then `ll-cli test-cut results {path} --material ID`"
                    )),
                    Err(e) => {
                        out::err_line(&format!("couldn't write {path}: {e}"));
                        ExitCode::FAILURE
                    }
                },
                Err(e) => usage(&e),
            }
        }
        [a, b, rest @ ..] if a == "test-cut" && b == "results" => test_results(rest),
        [a, rest @ ..] if a == "time-calibrate" => time_calibrate(rest),
        [a, b, rest @ ..] if a == "test-cut" && b == "bend" => {
            match out_path(rest, "ll-test-cut-bend.svg") {
                Ok(path) => {
                    let code = write_checked(&bendfit::bend_test(), &path);
                    if code == ExitCode::SUCCESS {
                        out::line(
                            "Top row: slots vertical. Bottom row: slots horizontal. Dots: 1 = 1.0, 2 = 1.5, 3 = 2.0 mm links.",
                        );
                        out::line(
                            "Formers (dots 1–6): R25, R35, R50, R75, R100, R150 mm. Bend each panel over the formers,",
                        );
                        out::line(
                            "10 times, then hold 24 h. Record the smallest radius with no cracks, per panel.",
                        );
                    }
                    code
                }
                Err(e) => usage(&e),
            }
        }
        [a, b, rest @ ..] if a == "test-cut" && (b == "inlay-pockets" || b == "inlay-inserts") => {
            let pockets = b == "inlay-pockets";
            let default = if pockets {
                "ll-inlay-pockets.svg"
            } else {
                "ll-inlay-inserts.svg"
            };
            match kerf_and_path(rest, default) {
                Ok((kerf, path)) => {
                    let doc = if pockets {
                        bendfit::inlay_pockets(kerf)
                    } else {
                        bendfit::inlay_inserts(kerf)
                    };
                    let code = write_checked(&doc, &path);
                    if code == ExitCode::SUCCESS {
                        let steps: Vec<String> = bendfit::ladder()
                            .iter()
                            .enumerate()
                            .map(|(i, c)| format!("{}: {:+.3}", i + 1, f64::from(*c) / 1000.0))
                            .collect();
                        out::line(&format!(
                            "Columns (dot marks) → gap per side in mm: {}",
                            steps.join("  ")
                        ));
                        if !pockets {
                            out::line(
                                "Cut the inserts on the same passes as the pockets (no extra release pass), then flip them face down to fit.",
                            );
                        }
                    }
                    code
                }
                Err(e) => usage(&e),
            }
        }
        [a] if a == "profiles" => profiles(),
        [a, rest @ ..] if a == "lamp" => match lamp_options(rest) {
            Ok((l, dir, shot)) => match lamp::make(&l) {
                Ok(made) => {
                    for (name, doc) in &made.sheets {
                        let code = write_checked(doc, &format!("{dir}/{name}"));
                        if code != ExitCode::SUCCESS {
                            return code;
                        }
                    }
                    let path = format!("{dir}/lamp_wrap-preview.svg");
                    if let Err(e) = out::write_file(&path, &made.preview) {
                        out::err_line(&format!("couldn't write {path}: {e}"));
                        return ExitCode::FAILURE;
                    }
                    out::line(&format!("wrote {path} (a preview, not a cut file)"));
                    let path = format!("{dir}/lamp_shadow-preview.svg");
                    if let Err(e) = out::write_file(&path, &made.shadow) {
                        out::err_line(&format!("couldn't write {path}: {e}"));
                        return ExitCode::FAILURE;
                    }
                    out::line(&format!(
                        "wrote {path} (the light on a wall, not a cut file)"
                    ));
                    for line in &made.lines {
                        out::line(line);
                    }
                    if let Some(shot) = &shot {
                        match mockup::lamp(&made.shade, shot) {
                            Ok((px, size, lines)) => {
                                if let Err(e) = out::write_png(&shot.out, &px, size) {
                                    out::err_line(&format!("couldn't write {}: {e}", shot.out));
                                    return ExitCode::FAILURE;
                                }
                                for line in &lines {
                                    out::line(line);
                                }
                                out::line(&format!("wrote {}", shot.out));
                            }
                            Err(e) => {
                                out::err_line(&format!("error: {e}"));
                                return ExitCode::FAILURE;
                            }
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    out::err_line(&format!("error: {e}"));
                    ExitCode::FAILURE
                }
            },
            Err(e) => usage(&e),
        },
        [a, rest @ ..] if a == "inlay" => match inlay::parse(rest) {
            Ok(o) => match inlay::run(&o) {
                Ok((files, lines)) => {
                    for l in &lines {
                        if l.starts_with("error") {
                            out::err_line(l);
                        } else if !l.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                            out::line(l);
                        }
                    }
                    if files.is_empty() {
                        return ExitCode::FAILURE;
                    }
                    for (name, doc) in &files {
                        let code = write_checked(doc, &format!("{}/{name}", o.dir));
                        if code != ExitCode::SUCCESS {
                            return code;
                        }
                    }
                    for l in lines
                        .iter()
                        .filter(|l| l.chars().next().is_some_and(|c| c.is_ascii_digit()))
                    {
                        out::line(l);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    out::err_line(&format!("error: {e}"));
                    ExitCode::FAILURE
                }
            },
            Err(e) => usage(&e),
        },
        [a, rest @ ..] if a == "offcuts" => match offcuts::command(rest) {
            Ok(lines) => {
                for l in &lines {
                    out::line(l);
                }
                ExitCode::SUCCESS
            }
            Err(e) => usage(&e),
        },
        [a, rest @ ..] if a == "mandala" => match mandala::parse(rest) {
            Ok((mut opts, dir)) => {
                if !opts.no_offcuts {
                    opts.offcuts = offcuts::load_for(&opts.rules.material, opts.thickness);
                }
                match material_line(&opts.rules).and_then(|()| mandala::run(&opts)) {
                    Ok(outcome) => {
                        for line in &outcome.report {
                            out::line(line);
                        }
                        if outcome.sheets.is_empty() {
                            return ExitCode::FAILURE;
                        }
                        let mut seeded = false;
                        for sheet in &outcome.sheets {
                            let path = format!("{dir}/{}", sheet.name);
                            let code = write_for(&sheet.doc, &path, opts.rules.software);
                            if code != ExitCode::SUCCESS {
                                return code;
                            }
                            // The sheet as GRBL G-code too.
                            if let Some(s_max) = opts.gcode {
                                let text = ll_export::gcode::write(&sheet.doc, sheet.cut, s_max);
                                let p =
                                    format!("{}.gcode", path.strip_suffix(".svg").unwrap_or(&path));
                                match out::write_file(&p, &text) {
                                    Ok(()) => {
                                        out::line(&format!("wrote {p}"));
                                    }
                                    Err(e) => {
                                        out::err_line(&format!("couldn't write {p}: {e}"));
                                        return ExitCode::FAILURE;
                                    }
                                }
                                seeded = true;
                            }
                            // The sheet as a LightBurn project too.
                            if let Some(template) = &opts.lbrn2 {
                                let template = template.as_deref();
                                let (text, seeds) =
                                    ll_export::lbrn2::write(&sheet.doc, sheet.cut, template);
                                seeded |= seeds;
                                let p =
                                    format!("{}.lbrn2", path.strip_suffix(".svg").unwrap_or(&path));
                                match out::write_file(&p, &text) {
                                    Ok(()) => {
                                        out::line(&format!("wrote {p}"));
                                    }
                                    Err(e) => {
                                        out::err_line(&format!("couldn't write {p}: {e}"));
                                        return ExitCode::FAILURE;
                                    }
                                }
                            }
                            out::line(&format!("    {} · {}", sheet.contents, sheet.time));
                        }
                        if seeded {
                            out::line(
                                "note: the .lbrn2 and .gcode settings are seeds (the speed and passes of the wood each sheet is, powers 100 % cut, 15 % score, 20 % engrave): check them before cutting, run a .gcode once at power 0 first, or for LightBurn save your own settings as a template and pass it to --lbrn2.",
                            );
                        }
                        out::line(&format!("Cutting time in all: {}.", outcome.total_time));
                        if !opts.no_offcuts {
                            for l in offcuts::after_run(
                                &opts.offcuts,
                                &outcome.sheets,
                                &dir,
                                opts.thickness,
                            ) {
                                out::line(&l);
                            }
                        }
                        let html = format!("{dir}/00_mandala_assembly.html");
                        if let Err(e) = out::write_file(&html, &outcome.assembly_html) {
                            out::err_line(&format!("couldn't write {html}: {e}"));
                            return ExitCode::FAILURE;
                        }
                        out::line(&format!(
                            "wrote {html} (assembly sheet: open it in a browser and print it)"
                        ));
                        for (name, bytes) in &outcome.prints {
                            let path = format!("{dir}/{name}");
                            if let Err(e) = out::write_bytes(&path, bytes) {
                                out::err_line(&format!("couldn't write {path}: {e}"));
                                return ExitCode::FAILURE;
                            }
                            out::line(&format!("wrote {path}"));
                        }
                        for line in &outcome.assembly {
                            out::line(line);
                        }
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        out::err_line(&format!("error: {e}"));
                        ExitCode::FAILURE
                    }
                }
            }
            Err(e) => usage(&e),
        },
        [a, b, id] if a == "profiles" && b == "copy" => copy_profile(id),
        [a, rest @ ..] if a == "mockup" => match mockup::parse(rest) {
            Ok(o) => match mockup::run(&o) {
                Ok((made, lines)) => {
                    for l in &lines {
                        out::line(l);
                    }
                    let wrote = match &made {
                        mockup::Made::Png(px, size) => out::write_png(&o.out, px, *size),
                        mockup::Made::Glb(bytes) => out::write_bytes(&o.out, bytes),
                    };
                    match wrote {
                        Ok(()) => out::line(&format!("wrote {}", o.out)),
                        Err(e) => {
                            out::err_line(&format!("couldn't write {}: {e}", o.out));
                            ExitCode::FAILURE
                        }
                    }
                }
                Err(e) => {
                    out::err_line(&format!("error: {e}"));
                    ExitCode::FAILURE
                }
            },
            Err(e) => usage(&e),
        },
        [a, words @ ..] if a == "led-strips" => {
            let words: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
            let mut n = 0;
            for st in ll_model::led::STRIPS {
                let hay = format!("{} {}", st.id, st.name).to_lowercase();
                if !words.iter().all(|w| hay.contains(w.as_str())) {
                    continue;
                }
                n += 1;
                let power = if st.watts_per_metre > 0 {
                    format!(", up to {} W/m", st.watts_per_metre)
                } else {
                    String::new()
                };
                out::line(&format!(
                    "{:<26} {}; {} V{power}; a ring needs a {} mm gap ({})",
                    st.id,
                    st.name,
                    st.volts,
                    ll_export::svg::write::mm(st.gap()),
                    st.note
                ));
            }
            out::line(&format!(
                "{n} strip{}. Give one to `mandala --led-ring N=ID` (N: the gap, 1 = between the back two layers; `all` for every gap), or a strip's width (N=12.5mm). Widths are as listed: measure your strip, and give the gap with --layer-gap N=MM if it's tight.",
                if n == 1 { "" } else { "s" }
            ));
            ExitCode::SUCCESS
        }
        [a, rest @ ..] if a == "filaments" => match filaments::main(rest) {
            Ok(lines) => {
                for l in &lines {
                    out::line(l);
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                out::err_line(&format!("error: {e}"));
                ExitCode::FAILURE
            }
        },
        [a, rest @ ..] if a == "print-coupon" => match print::main(rest) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                out::err_line(&format!("error: {e}"));
                ExitCode::FAILURE
            }
        },
        [a, rest @ ..] if a == "sign" => match sign::parse(rest) {
            Ok(o) => match material_line(&o.rules).and_then(|()| sign::run(&o)) {
                Ok((doc, lines)) => {
                    for l in &lines {
                        out::line(l);
                    }
                    write_for(&doc, &o.out, o.rules.software)
                }
                Err(e) => {
                    out::err_line(&format!("error: {e}"));
                    ExitCode::FAILURE
                }
            },
            Err(e) => usage(&e),
        },
        [a, rest @ ..] if a == "tiles" => match tiles::parse(rest) {
            Ok(o) => match material_line(&o.rules).and_then(|()| tiles::run(&o)) {
                Ok(made) => {
                    for line in &made.lines {
                        out::line(line);
                    }
                    for (name, doc) in &made.sheets {
                        let code = write_for(doc, &format!("{}/{name}", o.dir), o.rules.software);
                        if code != ExitCode::SUCCESS {
                            return code;
                        }
                    }
                    for (name, text) in &made.files {
                        let path = format!("{}/{name}", o.dir);
                        if let Err(e) = out::write_file(&path, text) {
                            out::err_line(&format!("error: {e}"));
                            return ExitCode::FAILURE;
                        }
                        out::line(&format!("wrote {path}"));
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    out::err_line(&format!("error: {e}"));
                    ExitCode::FAILURE
                }
            },
            Err(e) => usage(&e),
        },
        [a, rest @ ..] if a == "starmap" => match starmap::parse(rest) {
            Ok(o) => match material_line(&o.rules).and_then(|()| starmap::run(&o)) {
                Ok((doc, lines)) => {
                    for l in &lines {
                        out::line(l);
                    }
                    write_for(&doc, &o.out, o.rules.software)
                }
                Err(e) => {
                    out::err_line(&format!("error: {e}"));
                    ExitCode::FAILURE
                }
            },
            Err(e) => usage(&e),
        },
        [a, rest @ ..] if a == "soundwave" => match soundwave::parse(rest) {
            Ok(o) => match material_line(&o.rules).and_then(|()| soundwave::run(&o)) {
                Ok((doc, lines)) => {
                    for l in &lines {
                        out::line(l);
                    }
                    write_for(&doc, &o.out, o.rules.software)
                }
                Err(e) => {
                    out::err_line(&format!("error: {e}"));
                    ExitCode::FAILURE
                }
            },
            Err(e) => usage(&e),
        },
        [a, rest @ ..] if a == "ornament" => match ornament::parse(rest) {
            Ok((opts, path)) => {
                match material_line(&opts.rules).and_then(|()| ornament::run(&opts)) {
                    Ok(outcome) => {
                        for line in &outcome.report {
                            out::line(line);
                        }
                        if !outcome.sheets.is_empty() {
                            // A set: one file per sheet, NN appended to the name.
                            let base = path.as_deref().unwrap_or("ll-ornament-set.svg");
                            let stem = base.strip_suffix(".svg").unwrap_or(base);
                            for (k, doc) in outcome.sheets.iter().enumerate() {
                                let code = write_for(
                                    doc,
                                    &format!("{stem}-{:02}.svg", k + 1),
                                    opts.rules.software,
                                );
                                if code != ExitCode::SUCCESS {
                                    return code;
                                }
                            }
                            return ExitCode::SUCCESS;
                        }
                        match outcome.doc {
                            Some(doc) => write_for(
                                &doc,
                                path.as_deref().unwrap_or("ll-ornament.svg"),
                                opts.rules.software,
                            ),
                            None => ExitCode::FAILURE,
                        }
                    }
                    Err(e) => {
                        out::err_line(&format!("error: {e}"));
                        ExitCode::FAILURE
                    }
                }
            }
            Err(e) => usage(&e),
        },
        [a, rest @ ..] if a == "stack" => match stack::parse(rest) {
            Ok((opts, path)) => match material_line(&opts.rules).and_then(|()| stack::run(&opts)) {
                Ok(outcome) => {
                    for line in &outcome.report {
                        out::line(line);
                    }
                    match outcome.doc {
                        Some(doc) => {
                            let code = write_for(
                                &doc,
                                path.as_deref().unwrap_or("ll-stack.svg"),
                                opts.rules.software,
                            );
                            if code == ExitCode::SUCCESS {
                                for line in &outcome.assembly {
                                    out::line(line);
                                }
                            }
                            code
                        }
                        None => ExitCode::FAILURE,
                    }
                }
                Err(e) => {
                    out::err_line(&format!("error: {e}"));
                    ExitCode::FAILURE
                }
            },
            Err(e) => usage(&e),
        },
        [other, ..] => usage(&format!("unknown command `{other}`")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = out::args().skip(1).collect();
    run(&args)
}
