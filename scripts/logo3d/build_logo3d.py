"""SJK's gold starburst emblem in 3D (the menus' emblem since 02/12/2026).

The starburst is measured from the 2048 original (silhouette per angle):
spikes every 15 degrees in an 8-fold (D4) symmetry, all radial with ~15 degree
half-angles, plus small copper slats at 7.5 / 37.5 degrees:
  0, 45 deg   long gold blades (tips 1.00 / 1.06) with a raised inner panel,
              two nested chevrons (copper, then pale gold) and an engraved line
  15 deg      gold blades (0.90), each with an engraved name plate near the ring
  30 deg      copper blades (0.875)
  7.5, 37.5   copper slats (0.805 / 0.825): parallel strips with a point and a lit line
Every blade is a ridged plate: two flat facets meeting on its axis, falling to
the edges and the tip. Layers are stacked so each upper blade covers the ones
below cleanly. Materials are real metals (brushed along each blade), so the
light moves as the emblem turns; the engraving is an atlas of our own
Aurebesh-style letters (make_engraving.py) that reads correctly on both faces.

v4 models the core too (no painted relief left):
  dish       a lathed spun-copper dish: raised inner disc with a lit lip, a dotted
             band, a groove holding the real glowing ring (an emissive tube, so
             it lights the copper around it), six tick stars, then a dark
             engraved tech band with brackets under the steel ring
  sword      dark gunmetal rails and K with inset faces; the channel between the
             rails is a dark glass readout with cyan 7-segment digits, rail
             lights and, under the ring, a cyan cluster, a grille and a gold
             tip between the converging rails (three points, as in the painting)

Run: blender -b --factory-startup --python build_logo3d_v4.py -- <dir> [render] [cycles] [res=1024] [shot=front,...] [layers]
(`layers` renders the menu's two pictures for menu_layers.py instead of the shots)
"""
import json
import math
import sys
from pathlib import Path

import bmesh
import bpy
import numpy as np
from mathutils import Vector

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
DIR = Path(argv[0]).resolve() if argv else Path(__file__).parent.resolve()
RENDER = "render" in argv
CYCLES = "cycles" in argv
N = next((int(a) for a in argv[1:] if a.isdigit()), 1024)
RES = next((int(a[4:]) for a in argv if a.startswith("res=")), 1024)
ONLY = next((a[5:].split(",") for a in argv if a.startswith("shot=")), None)
SAMPLES = next((int(a[8:]) for a in argv if a.startswith("samples=")), 256)
# The lamps (watts), the world's strength and the exposure; `light=front:300,...`
# overrides some, to try a change without editing.
LIGHT = {"key": 180.0, "front": 200.0, "soft": 45.0, "rim": 120.0, "world": 0.35, "exposure": -0.6}
for a in argv:
    if a.startswith("light="):
        LIGHT.update({k: float(v) for k, v in (kv.split(":") for kv in a[6:].split(","))})

# ---------------------------------------------------------------------------
# Core measurements (v2; 1.0 = half the 2048 image; y up)
# ---------------------------------------------------------------------------
GAP, SPINE, OUTER, TIP = 0.021, 0.044, 0.067, 0.977
SLOT_Y = (-0.745, 0.57)         # glass channel: from the gold tip up to the open slot
GOLD_TIP = (-0.735, -1.004)
RING = (0.300, 0.334)
ARM_W = 0.053
ARMS = [("xy-", 0.052, 0.123), ("xy+", 0.017, 0.176), ("xy-", -0.0217, -0.182)]
H_RELIEF = 0.075
Z_RING, Z_SLOT, Z_FLANGE, Z_SPINE, Z_ARM = 0.124, 0.096, 0.140, 0.158, 0.140
CORE_R = 0.337        # the painted dish stops under the ring

# ---------------------------------------------------------------------------
# Blade measurements
# ---------------------------------------------------------------------------
RB = 0.320            # every blade starts on this circle, under the ring
#        rep angle, tip r, half-angle, edge z, ridge z, material, kind
BLADES = [
    (7.5,  0.805,  0.0, 0.006, 0.011, "SlatCopper", "slat"),
    (37.5, 0.825,  0.0, 0.006, 0.011, "SlatCopper", "slat"),
    (30.0, 0.875, 15.0, 0.012, 0.064, "Copper", "copper"),
    (15.0, 0.900, 15.0, 0.022, 0.080, "OldGold", "gold"),
    (0.0,  1.000, 14.0, 0.036, 0.104, "Gold", "main"),
    (45.0, 1.060, 14.0, 0.036, 0.104, "Gold", "main"),
]
RIM = 0.015           # the main blades' raised inner panel sits this far in
PANEL_LIFT, CHEV_LIFT = 0.0035, 0.0075
Z_PLATE = 0.114
LINES = json.loads((DIR / "engrave_lines.json").read_text())
LINE_INDEX = {l["text"]: i for i, l in enumerate(LINES["lines"])}
# engraved line per main blade (by world angle) and per gold blade's plate
MAIN_TEXT = {0: "SOL JEDI KNIGHT", 180: "THE FORCE", 45: "PEACE", 135: "KNOWLEDGE",
             225: "SERENITY", 315: "HARMONY"}
PLATE_TEXT = {15: "SOL", 75: "SJK", 105: "SJK", 165: "SOL",
              195: "JEDI", 255: "KNIGHT", 285: "KNIGHT", 345: "JEDI"}


def d4(a):
    """The 8-fold orbit of an octant angle (deg), unique, 0..360."""
    out = []
    for b in (a, 90 - a, 90 + a, 180 - a, 180 + a, 270 - a, 270 + a, 360 - a):
        b = round(b % 360, 4)
        if all(abs(b - c) > 1e-3 for c in out):
            out.append(b)
    return sorted(out)


bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
col = bpy.data.collections.new("SJK_Logo_Old")
scene.collection.children.link(col)


def load(name, linear=False):
    img = bpy.data.images.load(str(DIR / name))
    if linear:
        img.colorspace_settings.name = "Non-Color"
    return img


def pixels(img):
    w, h = img.size
    a = np.empty(w * h * 4, np.float32)
    img.pixels.foreach_get(a)
    return a.reshape(h, w, 4)


# ---------------------------------------------------------------------------
# Materials
# ---------------------------------------------------------------------------
def new_mat(name):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    return m, m.node_tree.nodes, m.node_tree.links, m.node_tree.nodes["Principled BSDF"]


img_atlas = load("engrave_atlas.png", True)
NL = len(LINES["lines"])


def emissive(name, color, strength):
    m, Nd, L, b = new_mat(name)
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Emission Color"].default_value = (*color, 1)
    b.inputs["Emission Strength"].default_value = strength
    b.inputs["Roughness"].default_value = 0.3
    return m


def polar(Nd, L):
    """(r, angle in turns 0..1) of the object-space point."""
    tc = Nd.new("ShaderNodeTexCoord")
    sp = Nd.new("ShaderNodeSeparateXYZ")
    L.new(tc.outputs["Object"], sp.inputs[0])
    r = math_node(Nd, L, "SQRT", math_node(Nd, L, "ADD",
                  math_node(Nd, L, "MULTIPLY", sp.outputs["X"], sp.outputs["X"]),
                  math_node(Nd, L, "MULTIPLY", sp.outputs["Y"], sp.outputs["Y"])))
    a = math_node(Nd, L, "ADD", math_node(Nd, L, "DIVIDE",
                  math_node(Nd, L, "ARCTAN2", sp.outputs["Y"], sp.outputs["X"]), 2 * math.pi), 0.5)
    return r, a


def spun(name, color, rough, glow=0.0):
    """Spun metal: concentric brushing round the dish centre, lit warm from the
    glowing ring (glow = emission near the ring, falling off to the centre)."""
    m, Nd, L, b = new_mat(name)
    b.inputs["Metallic"].default_value = 1.0
    b.inputs["Base Color"].default_value = (*color, 1)
    r, a = polar(Nd, L)
    if "Anisotropic" in b.inputs:
        b.inputs["Anisotropic"].default_value = 0.6
        tg = Nd.new("ShaderNodeTangent")
        tg.direction_type = "RADIAL"
        tg.axis = "Z"
        L.new(tg.outputs["Tangent"], b.inputs["Tangent"])
    nz = Nd.new("ShaderNodeTexNoise")
    nz.noise_dimensions = "2D"
    nz.inputs["Detail"].default_value = 6.0
    cb = Nd.new("ShaderNodeCombineXYZ")
    L.new(math_node(Nd, L, "MULTIPLY", r, 1500.0), cb.inputs["X"])
    L.new(math_node(Nd, L, "MULTIPLY", a, 6.0), cb.inputs["Y"])
    L.new(cb.outputs[0], nz.inputs["Vector"])
    rr = Nd.new("ShaderNodeMapRange")
    rr.inputs["To Min"].default_value, rr.inputs["To Max"].default_value = rough - 0.07, rough + 0.07
    L.new(nz.outputs["Fac"], rr.inputs["Value"])
    L.new(rr.outputs["Result"], b.inputs["Roughness"])
    bp = Nd.new("ShaderNodeBump")
    bp.inputs["Strength"].default_value = 0.06
    bp.inputs["Distance"].default_value = 0.0004
    L.new(nz.outputs["Fac"], bp.inputs["Height"])
    L.new(bp.outputs["Normal"], b.inputs["Normal"])
    if glow:
        fall = Nd.new("ShaderNodeMapRange")
        fall.inputs["From Min"].default_value, fall.inputs["From Max"].default_value = 0.05, 0.235
        fall.inputs["To Min"].default_value, fall.inputs["To Max"].default_value = 0.4, 1.0
        L.new(r, fall.inputs["Value"])
        b.inputs["Emission Color"].default_value = (1.0, 0.33, 0.06, 1)
        L.new(math_node(Nd, L, "MULTIPLY", math_node(Nd, L, "POWER", fall.outputs["Result"], 2.0), glow),
              b.inputs["Emission Strength"])
    return m


def band_mask(Nd, L, r, lo, hi):
    return math_node(Nd, L, "MULTIPLY", math_node(Nd, L, "GREATER_THAN", r, lo),
                     math_node(Nd, L, "LESS_THAN", r, hi))


def tick_ring():
    """The tick ring over the dark band: ticks every 2 degrees and a longer one
    every 10, lit orange, on a disc of its own so the menu can turn it."""
    m = bpy.data.materials.new("TickRing")
    m.use_nodes = True
    Nd, L = m.node_tree.nodes, m.node_tree.links
    Nd.remove(Nd["Principled BSDF"])
    r, a = polar(Nd, L)

    def ticks(n, duty):
        return math_node(Nd, L, "LESS_THAN", math_node(Nd, L, "FRACT", math_node(Nd, L, "MULTIPLY", a, n)), duty)

    lit = math_node(Nd, L, "MAXIMUM",
                    math_node(Nd, L, "MULTIPLY", band_mask(Nd, L, r, 0.268, 0.277), ticks(180.0, 0.22)),
                    math_node(Nd, L, "MULTIPLY", band_mask(Nd, L, r, 0.268, 0.287), ticks(36.0, 0.05)))
    em = Nd.new("ShaderNodeEmission")
    em.inputs["Color"].default_value = (1.0, 0.42, 0.12, 1)
    em.inputs["Strength"].default_value = 1.1
    tr = Nd.new("ShaderNodeBsdfTransparent")
    mix = Nd.new("ShaderNodeMixShader")
    L.new(lit, mix.inputs["Fac"])
    L.new(tr.outputs[0], mix.inputs[1])
    L.new(em.outputs[0], mix.inputs[2])
    L.new(mix.outputs[0], Nd["Material Output"].inputs["Surface"])
    return m


def tech_band():
    """Dark band under the ring with two fine grooves cut into dark gunmetal
    (its ticks are the tick ring's, laid over it)."""
    m, Nd, L, b = new_mat("TechBand")
    b.inputs["Metallic"].default_value = 1.0
    b.inputs["Base Color"].default_value = (0.13, 0.11, 0.10, 1)
    b.inputs["Roughness"].default_value = 0.36
    r, a = polar(Nd, L)
    cut = math_node(Nd, L, "MAXIMUM", band_mask(Nd, L, r, 0.2645, 0.2660),
                    band_mask(Nd, L, r, 0.2905, 0.2920))
    bp = Nd.new("ShaderNodeBump")
    bp.invert = True
    bp.inputs["Strength"].default_value = 0.8
    bp.inputs["Distance"].default_value = 0.0008
    L.new(cut, bp.inputs["Height"])
    L.new(bp.outputs["Normal"], b.inputs["Normal"])
    # the cuts catch the orange light: a faint warm glow inside them
    b.inputs["Emission Color"].default_value = (1.0, 0.45, 0.15, 1)
    L.new(math_node(Nd, L, "MULTIPLY", cut, 1.2), b.inputs["Emission Strength"])
    return m


def math_node(Nd, L, op, a, b=None, clamp=False):
    n = Nd.new("ShaderNodeMath")
    n.operation = op
    n.use_clamp = clamp
    for i, v in enumerate((a, b)):
        if v is None:
            continue
        if isinstance(v, (int, float)):
            n.inputs[i].default_value = v
        else:
            L.new(v, n.inputs[i])
    return n.outputs[0]


def metal(name, color, rough, aniso=0.35, vary=0.06):
    """Brushed metal along each blade (UV "Brush": u runs along the blade),
    with the engraving atlas cut in where the "Text" UV lands in [0,1]^2."""
    m, Nd, L, b = new_mat(name)
    b.inputs["Metallic"].default_value = 1.0
    if "Anisotropic" in b.inputs:
        b.inputs["Anisotropic"].default_value = aniso
        tg = Nd.new("ShaderNodeTangent")
        tg.direction_type = "UV_MAP"
        tg.uv_map = "Brush"
        L.new(tg.outputs["Tangent"], b.inputs["Tangent"])
    # brushing: noise squeezed across the blade
    ub = Nd.new("ShaderNodeUVMap"); ub.uv_map = "Brush"
    mp = Nd.new("ShaderNodeMapping")
    mp.inputs["Scale"].default_value = (6.0, 1400.0, 1.0)
    nz = Nd.new("ShaderNodeTexNoise")
    nz.inputs["Scale"].default_value = 1.0
    nz.inputs["Detail"].default_value = 6.0
    L.new(ub.outputs["UV"], mp.inputs["Vector"])
    L.new(mp.outputs["Vector"], nz.inputs["Vector"])
    # slow tone drift so large faces are not flat colour
    mp2 = Nd.new("ShaderNodeMapping")
    mp2.inputs["Scale"].default_value = (5.0, 9.0, 1.0)
    nz2 = Nd.new("ShaderNodeTexNoise")
    nz2.inputs["Detail"].default_value = 3.0
    L.new(ub.outputs["UV"], mp2.inputs["Vector"])
    L.new(mp2.outputs["Vector"], nz2.inputs["Vector"])
    # engraving lookup
    ut = Nd.new("ShaderNodeUVMap"); ut.uv_map = "Text"
    sp = Nd.new("ShaderNodeSeparateXYZ")
    L.new(ut.outputs["UV"], sp.inputs[0])
    x, y = sp.outputs["X"], sp.outputs["Y"]
    inside = math_node(Nd, L, "MULTIPLY",
                       math_node(Nd, L, "MULTIPLY", math_node(Nd, L, "GREATER_THAN", x, 0.0),
                                 math_node(Nd, L, "LESS_THAN", x, 1.0)),
                       math_node(Nd, L, "MULTIPLY", math_node(Nd, L, "GREATER_THAN", y, 0.0),
                                 math_node(Nd, L, "LESS_THAN", y, 1.0)))
    at = Nd.new("ShaderNodeAttribute")
    at.attribute_type = "OBJECT"
    at.attribute_name = "text_line"
    yc = math_node(Nd, L, "MAXIMUM", math_node(Nd, L, "MINIMUM", y, 0.995), 0.005)
    band = math_node(Nd, L, "SUBTRACT", float(NL - 1), at.outputs["Fac"])
    ay = math_node(Nd, L, "DIVIDE", math_node(Nd, L, "ADD", band, yc), float(NL))
    cb = Nd.new("ShaderNodeCombineXYZ")
    L.new(x, cb.inputs["X"])
    L.new(ay, cb.inputs["Y"])
    tx = Nd.new("ShaderNodeTexImage")
    tx.image = img_atlas
    tx.interpolation = "Cubic"
    tx.extension = "EXTEND"
    L.new(cb.outputs[0], tx.inputs["Vector"])
    eng = math_node(Nd, L, "MULTIPLY", tx.outputs["Color"], inside)
    # colour: base, drifting a little, darkened in the cuts
    rgb = Nd.new("ShaderNodeRGB")
    rgb.outputs[0].default_value = (*color, 1)
    drift = Nd.new("ShaderNodeMix"); drift.data_type = "RGBA"; drift.blend_type = "MULTIPLY"
    L.new(math_node(Nd, L, "MULTIPLY", nz2.outputs["Fac"], vary * 2), drift.inputs[0])
    L.new(rgb.outputs[0], drift.inputs[6])
    drift.inputs[7].default_value = (0.78, 0.74, 0.70, 1)
    cut = Nd.new("ShaderNodeMix"); cut.data_type = "RGBA"
    L.new(math_node(Nd, L, "MULTIPLY", eng, 0.85), cut.inputs[0])
    L.new(drift.outputs[2], cut.inputs[6])
    cut.inputs[7].default_value = (color[0] * 0.18, color[1] * 0.14, color[2] * 0.11, 1)
    # seams: darken where plates step over each other
    ao = Nd.new("ShaderNodeAmbientOcclusion")
    ao.inputs["Distance"].default_value = 0.03
    ao.only_local = True
    aoc = Nd.new("ShaderNodeMapRange")
    aoc.inputs["From Min"].default_value, aoc.inputs["From Max"].default_value = 0.15, 0.9
    aoc.inputs["To Min"].default_value, aoc.inputs["To Max"].default_value = 0.12, 1.0
    L.new(ao.outputs["AO"], aoc.inputs["Value"])
    seam = Nd.new("ShaderNodeMix"); seam.data_type = "RGBA"; seam.blend_type = "MULTIPLY"
    seam.inputs[0].default_value = 1.0
    L.new(cut.outputs[2], seam.inputs[6])
    L.new(aoc.outputs["Result"], seam.inputs[7])
    L.new(seam.outputs[2], b.inputs["Base Color"])
    # roughness: brushed streaks, rougher in the cuts
    rr = Nd.new("ShaderNodeMapRange")
    rr.inputs["To Min"].default_value, rr.inputs["To Max"].default_value = rough - 0.07, rough + 0.07
    L.new(nz.outputs["Fac"], rr.inputs["Value"])
    L.new(math_node(Nd, L, "ADD", rr.outputs["Result"], math_node(Nd, L, "MULTIPLY", eng, 0.3)),
          b.inputs["Roughness"])
    # normals: brushing, then the cut
    bp1 = Nd.new("ShaderNodeBump")
    bp1.inputs["Strength"].default_value = 0.05
    bp1.inputs["Distance"].default_value = 0.0004
    L.new(nz.outputs["Fac"], bp1.inputs["Height"])
    bp2 = Nd.new("ShaderNodeBump")
    bp2.invert = True
    bp2.inputs["Strength"].default_value = 1.0
    bp2.inputs["Distance"].default_value = 0.0016
    L.new(eng, bp2.inputs["Height"])
    L.new(bp1.outputs["Normal"], bp2.inputs["Normal"])
    L.new(bp2.outputs["Normal"], b.inputs["Normal"])
    return m


def gunmetal(name="Gunmetal", color=(0.26, 0.26, 0.28), lo=0.24, hi=0.38):
    m, Nd, L, b = new_mat(name)
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Metallic"].default_value = 1.0
    if "Anisotropic" in b.inputs:
        b.inputs["Anisotropic"].default_value = 0.55
    tc = Nd.new("ShaderNodeTexCoord")
    mp = Nd.new("ShaderNodeMapping")
    mp.inputs["Scale"].default_value = (420.0, 6.0, 420.0)
    nz = Nd.new("ShaderNodeTexNoise")
    nz.inputs["Detail"].default_value = 8.0
    bp = Nd.new("ShaderNodeBump")
    bp.inputs["Strength"].default_value = 0.08
    L.new(tc.outputs["Object"], mp.inputs["Vector"])
    L.new(mp.outputs["Vector"], nz.inputs["Vector"])
    L.new(nz.outputs["Fac"], bp.inputs["Height"])
    L.new(bp.outputs["Normal"], b.inputs["Normal"])
    rr = Nd.new("ShaderNodeMapRange")
    rr.inputs["To Min"].default_value, rr.inputs["To Max"].default_value = lo, hi
    L.new(nz.outputs["Fac"], rr.inputs["Value"])
    L.new(rr.outputs["Result"], b.inputs["Roughness"])
    return m


def glass():
    m, Nd, L, b = new_mat("ReadoutGlass")
    b.inputs["Base Color"].default_value = (0.008, 0.012, 0.014, 1)
    b.inputs["Metallic"].default_value = 0.0
    b.inputs["Roughness"].default_value = 0.12
    b.inputs["Emission Color"].default_value = (0.1, 0.55, 0.65, 1)
    b.inputs["Emission Strength"].default_value = 0.015
    return m


MAT = {
    "Gold": metal("Gold", (0.96, 0.62, 0.22), 0.27),
    "PaleGold": metal("PaleGold", (0.88, 0.62, 0.30), 0.36),
    "OldGold": metal("OldGold", (0.86, 0.52, 0.18), 0.30),
    "Copper": metal("Copper", (0.72, 0.26, 0.11), 0.29),
    "DarkCopper": metal("DarkCopper", (0.58, 0.23, 0.10), 0.33),
    "SlatCopper": metal("SlatCopper", (0.66, 0.24, 0.10), 0.28),
}
MAT_SLOT = glass()
MAT_STEEL = gunmetal("Gunmetal", (0.040, 0.044, 0.052), 0.20, 0.32)                                       # sword, K, ring
MAT_INSET = gunmetal("GunmetalInset", (0.030, 0.032, 0.038), 0.30, 0.42)
MAT_WALL = gunmetal("GunmetalWall", (0.09, 0.095, 0.11), 0.55, 0.7)   # letters' side walls
MAT_BRIGHT = gunmetal("PolishedSteel", (0.70, 0.70, 0.72), 0.12, 0.2)
MAT_CU = spun("SpunCopper", (0.20, 0.075, 0.03), 0.30, glow=1.3)
MAT_CU2 = spun("SpunCopperDark", (0.12, 0.045, 0.02), 0.34, glow=0.35)
MAT_LIP = spun("SpunGoldLip", (0.45, 0.26, 0.11), 0.22, glow=0.6)
MAT_BAND = tech_band()
MAT_GROOVE = emissive("GrooveGlow", (1.0, 0.30, 0.02), 0.7)
MAT_GLOW = emissive("GlowRing", (1.0, 0.36, 0.03), 2.4)
MAT_STAR = emissive("GlowStar", (1.0, 0.62, 0.25), 16.0)
MAT_DOT = emissive("GlowDot", (1.0, 0.50, 0.16), 9.0)
MAT_CYAN = emissive("Cyan", (0.30, 0.92, 1.0), 14.0)


def finish(name, me, mat, smooth=True):
    for p in me.polygons:
        p.use_smooth = smooth
    me.materials.append(mat)
    ob = bpy.data.objects.new(name, me)
    col.objects.link(ob)
    return ob


def mirror_z(ob, bevel=0.0, segments=3, flip_uv=False):
    m = ob.modifiers.new("MirrorZ", "MIRROR")
    m.use_axis = (False, False, True)
    m.use_mirror_merge = True
    m.merge_threshold = 1e-4
    m.use_mirror_u = flip_uv   # the back's text reads the right way round
    if bevel:
        b = ob.modifiers.new("Bevel", "BEVEL")
        b.width, b.segments = bevel, segments
        b.limit_method = "ANGLE"
        b.angle_limit = math.radians(30)
        b.harden_normals = True
    return ob


# ---------------------------------------------------------------------------
# Core: the painted dish inside the ring (v2's relief, cropped)
# ---------------------------------------------------------------------------
def lathe(name, profile, mats, seg=256, smooth=True, closed=False):
    """Revolve (r, z, material index) points round Z; the segment from point k
    to k+1 takes point k's material. r = 0 closes the centre with a fan."""
    bm = bmesh.new()
    rings = []
    for r, z, _ in profile:
        if r < 1e-9:
            rings.append([bm.verts.new((0, 0, z))])
        else:
            rings.append([bm.verts.new((r * math.cos(2 * math.pi * i / seg),
                                        r * math.sin(2 * math.pi * i / seg), z)) for i in range(seg)])
    for k in range(len(profile) - 1):
        a, b, mi = rings[k], rings[k + 1], profile[k][2]
        for i in range(seg):
            j = (i + 1) % seg
            if len(a) == 1:
                f = bm.faces.new((a[0], b[i], b[j]))
            else:
                f = bm.faces.new((a[i], a[j], b[j], b[i]))
            f.material_index = mi
            f.smooth = smooth
    if closed:
        bmesh.ops.remove_doubles(bm, verts=bm.verts[:], dist=1e-7)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    # open dish: outward (towards +z) on the top, flip if the first face points down
    if not closed and me.polygons[0].normal.z < 0:
        me.flip_normals()
    for mt in mats:
        me.materials.append(mt)
    ob = bpy.data.objects.new(name, me)
    col.objects.link(ob)
    return ob


def slabs(name, polys, z, mat, z0=0.0, bevel=0.0, smooth=False):
    """Closed prisms (z0..z) from 2D outlines, all in one mesh. z may be a
    list (one top height per outline)."""
    bm = bmesh.new()
    for n, pts in enumerate(polys):
        zt = z[n] if isinstance(z, (list, tuple)) else z
        area = sum(pts[j][0] * pts[(j + 1) % len(pts)][1] - pts[(j + 1) % len(pts)][0] * pts[j][1]
                   for j in range(len(pts)))
        if area < 0:
            pts = pts[::-1]
        top = [bm.verts.new((x, y, zt)) for x, y in pts]
        bot = [bm.verts.new((x, y, z0)) for x, y in pts]
        bm.faces.new(top)
        bm.faces.new(bot[::-1])
        for i in range(len(pts)):
            j = (i + 1) % len(pts)
            bm.faces.new((bot[i], bot[j], top[j], top[i]))
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = finish(name, me, mat, smooth=smooth)
    if bevel:
        b = ob.modifiers.new("Bevel", "BEVEL")
        b.width, b.segments = bevel, 2
        b.limit_method = "ANGLE"
        b.angle_limit = math.radians(30)
        b.harden_normals = True
    m = ob.modifiers.new("MirrorZ", "MIRROR")
    m.use_axis = (False, False, True)
    m.use_mirror_merge = False
    return ob


def rot(pts, deg, r0=0.0):
    """Points given as (radial, tangential) offsets at radius r0 -> xy at angle deg."""
    c, s = math.cos(math.radians(deg)), math.sin(math.radians(deg))
    return [((r0 + u) * c - v * s, (r0 + u) * s + v * c) for u, v in pts]


def disc(cx, cy, r, n=8):
    return [(cx + r * math.cos(2 * math.pi * i / n), cy + r * math.sin(2 * math.pi * i / n)) for i in range(n)]


# the dish: (r, z, material) from the centre out
CU, CU2, LIP, GROOVE, BAND = range(5)
R_GLOW = 0.240
DISH = [
    (0.000, 0.0745, CU), (0.060, 0.0740, CU), (0.126, 0.0724, CU), (0.1285, 0.0716, CU2),
    (0.1310, 0.0716, CU), (0.1335, 0.0723, CU), (0.184, 0.0700, CU),
    (0.1875, 0.0735, LIP), (0.1935, 0.0735, LIP), (0.197, 0.0650, CU2),
    (0.2265, 0.0650, LIP), (0.2290, 0.0670, GROOVE), (0.2305, 0.0520, GROOVE),
    (0.2495, 0.0520, GROOVE), (0.2510, 0.0670, LIP), (0.2560, 0.0670, BAND),
    (0.2585, 0.0600, BAND), (0.3005, 0.0600, BAND), (0.3005, 0.0, BAND),
]
mirror_z(lathe("CoreDish", DISH, [MAT_CU, MAT_CU2, MAT_LIP, MAT_GROOVE, MAT_BAND]))

# the glowing ring: a tube in the groove (a real light source in Cycles)
bm = bmesh.new()
bmesh.ops.create_circle(bm, cap_ends=False, segments=12, radius=0.0088)
prof = [v.co.copy() for v in bm.verts]
bm.free()
GLOW_RING = [(R_GLOW + p.x, 0.0565 + p.y, 0) for p in prof] + [(R_GLOW + prof[0].x, 0.0565 + prof[0].y, 0)]
# The whole tube lights the dish but is never seen: what shows is the neon,
# four arcs of the same tube with a glint in each gap, which the menu turns.
glow_light = mirror_z(lathe("GlowRing", GLOW_RING, [MAT_GLOW], closed=True))
for attr in ("visible_camera", "visible_glossy", "visible_transmission"):
    setattr(glow_light, attr, False)
NEON_GAP = 24.0       # degrees between two arcs, centred on 0, 90, 180 and 270


def arc_tube(name, prof, a0, a1, mat, seg=96):
    """The ring's tube profile (offsets round (R_GLOW, 0.0565)) swept from a0
    to a1 degrees round Z, with flat ends."""
    bm = bmesh.new()
    rings = []
    for i in range(seg + 1):
        t = math.radians(a0 + (a1 - a0) * i / seg)
        c, s = math.cos(t), math.sin(t)
        rings.append([bm.verts.new(((R_GLOW + p.x) * c, (R_GLOW + p.x) * s, 0.0565 + p.y)) for p in prof])
    n = len(prof)
    for i in range(seg):
        for k in range(n):
            bm.faces.new((rings[i][k], rings[i][(k + 1) % n], rings[i + 1][(k + 1) % n], rings[i + 1][k]))
    bm.faces.new(rings[0][::-1])
    bm.faces.new(rings[-1])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    return finish(name, me, mat)


for k in range(4):
    mirror_z(arc_tube(f"NeonArc_{k}", prof, 90 * k + NEON_GAP / 2, 90 * (k + 1) - NEON_GAP / 2, MAT_GLOW))

# a glint in each of the neon's gaps
STAR = [(0.032, 0), (0.0045, 0.0045), (0, 0.013), (-0.0045, 0.0045),
        (-0.032, 0), (-0.0045, -0.0045), (0, -0.013), (0.0045, -0.0045)]
slabs("GlowStars", [rot(STAR, a, R_GLOW) for a in (0, 90, 180, 270)], 0.0705, MAT_STAR)

# the tick ring, a lit pattern on a thin disc just over the dark band
TICKS = [(0.262, 0.0606, 0), (0.296, 0.0606, 0)]
mirror_z(lathe("TickRing", TICKS, [tick_ring()]))

# dot rows on the dark copper band, in the arcs between the stars
dots = []
for a0, a1 in ((8, 37), (53, 82), (98, 127), (143, 172)):
    for sgn in (1, -1):
        for k in range(8):
            a = math.radians(sgn * (a0 + (a1 - a0) * k / 7))
            dots.append(disc(0.2115 * math.cos(a), 0.2115 * math.sin(a), 0.0021))
slabs("GlowDots", dots, 0.0668, MAT_DOT)

# brackets bridging the tech band, every 45 degrees between the stars
BRACKET = [(0.0, -0.011), (0.036, -0.008), (0.036, 0.008), (0.0, 0.011)]
slabs("Brackets", [rot(BRACKET, 22.5 + 45 * k, 0.2595) for k in range(8)], 0.0675, MAT_STEEL,
      bevel=0.0015)
BOLT = [disc(*rot([(0.026, 0)], 22.5 + 45 * k, 0.2595)[0], 0.0028) for k in range(8)]
slabs("BracketBolts", BOLT, 0.0705, MAT_BRIGHT)


# ---------------------------------------------------------------------------
# Blades
# ---------------------------------------------------------------------------
def circle_hit(apex, s, r=RB):
    """Where the edge |v| = s (apex - u) meets the circle u^2 + v^2 = r^2."""
    a = 1 + s * s
    b = -2 * s * s * apex
    c = s * s * apex * apex - r * r
    u = (-b + math.sqrt(max(b * b - 4 * a * c, 0.0))) / (2 * a)
    return u, s * (apex - u)


def arc(p0, p1, r=RB, step=2.0):
    """Points on the circle strictly between p0 and p1, with the axis point
    (r, 0) included when the arc crosses it."""
    a0, a1 = math.atan2(p0[1], p0[0]), math.atan2(p1[1], p1[0])
    n = max(int(abs(math.degrees(a1 - a0)) / step), 1)
    angs = [a0 + (a1 - a0) * i / n for i in range(1, n)]
    if a0 * a1 < 0:
        angs = [a for a in angs if abs(a) > math.radians(step) * 0.3] + [0.0]
        angs.sort(reverse=a0 > a1)
    return [(r * math.cos(a), r * math.sin(a)) if a else (r, 0.0) for a in angs]


def kite(apex, s):
    """A blade outline: apex on the axis, straight edges of slope s, foot on
    the circle RB. Counter-clockwise, (u, v) local."""
    uc, w = circle_hit(apex, s)
    return [(apex, 0.0), (uc, w)] + arc((uc, w), (uc, -w)) + [(uc, -w)]


def chevron(apex, notch, s):
    """A '>' band between two parallel kites (apex > notch), footed on RB."""
    uo, wo = circle_hit(apex, s)
    ui, wi = circle_hit(notch, s)
    up = arc((uo, wo), (ui, wi))
    dn = arc((ui, -wi), (uo, -wo))
    return [(apex, 0.0), (uo, wo)] + up + [(ui, wi), (notch, 0.0), (ui, -wi)] + dn + [(uo, -wo)]


def facet_fn(apex, s, ze, zr):
    """The blade's two facets: z = ze on its edges and tip, zr at the ridge foot."""
    def H(u, v):
        return ze + (zr - ze) * ((apex - u) - abs(v) / s) / (apex - RB)
    return H


def text_uv_fn(theta, center, direction, length, text, h_max):
    """Map local points to the atlas band of `text`, laid along `direction`
    (local, unit) centred on `center`, fitted to `length`."""
    meta = LINES["lines"][LINE_INDEX[text]]
    h = min(h_max, length / (meta["width_units"] / LINES["cap_units"]))
    unit = h / LINES["cap_units"]
    d = np.array(direction, float)
    wd = (d[0] * math.cos(theta) - d[1] * math.sin(theta))
    wdy = (d[0] * math.sin(theta) + d[1] * math.cos(theta))
    if wd < -1e-6 or (abs(wd) <= 1e-6 and wdy < 0):
        d = -d                           # read left to right on screen
    up = np.array([-d[1], d[0]])
    P, W, BH = LINES["px_per_unit"], LINES["atlas_w"], LINES["band_px"]
    c = np.array(center, float)

    def f(u, v):
        p = np.array([u, v]) - c
        return (0.5 + (p @ d) / unit * P / W, 0.5 + (p @ up) / unit * P / BH)
    return f


OUTSIDE = (-10.0, -10.0)


def plate(name, pts, H, theta, mat, bevel=0.005, ridge=True, text_uv=None,
          text_side=None, line=None):
    """Extrude a local outline from z = 0 up to its top surface z = H(u, v),
    split along the axis (v = 0) into two flat facets; rotate by theta."""
    ct, st = math.cos(theta), math.sin(theta)
    area = sum(pts[i][0] * pts[(i + 1) % len(pts)][1] - pts[(i + 1) % len(pts)][0] * pts[i][1]
               for i in range(len(pts)))
    if area < 0:
        pts = pts[::-1]
    bm = bmesh.new()
    lay_b = bm.loops.layers.uv.new("Brush")
    lay_t = bm.loops.layers.uv.new("Text")
    top = [bm.verts.new((u * ct - v * st, u * st + v * ct, H(u, v))) for u, v in pts]
    bot = [bm.verts.new((u * ct - v * st, u * st + v * ct, 0.0)) for u, v in pts]
    n = len(pts)
    faces = []
    if ridge:
        axis = [i for i, (u, v) in enumerate(pts) if abs(v) < 1e-9]
        assert len(axis) == 2, (name, axis)
        i0, i1 = axis
        a = list(range(i0, i1 + 1))
        b = list(range(i1, n)) + list(range(0, i0 + 1))
        faces += [bm.faces.new([top[i] for i in a]), bm.faces.new([top[i] for i in b])]
    else:
        faces.append(bm.faces.new(top))
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new((bot[i], bot[j], top[j], top[i]))
    for f in bm.faces:
        is_top = f in faces
        if is_top:
            cu = sum(lp.vert.co.x * ct + lp.vert.co.y * st for lp in f.loops) / len(f.loops)
            cv = sum(-lp.vert.co.x * st + lp.vert.co.y * ct for lp in f.loops) / len(f.loops)
        for lp in f.loops:
            x, y = lp.vert.co.x, lp.vert.co.y
            u, v = x * ct + y * st, -x * st + y * ct
            lp[lay_b].uv = (u, v)
            ok = is_top and text_uv and (text_side is None or (cv < 0) == (text_side < 0))
            lp[lay_t].uv = text_uv(u, v) if ok else OUTSIDE
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = finish(name, me, mat, smooth=False)
    ob["text_line"] = float(LINE_INDEX[line]) if line else 0.0
    return mirror_z(ob, bevel, segments=2, flip_uv=True)


footprints = []       # (layer z order, polygon world xy, H world fn) for the overlap check

SLAT_W, SLAT_TIP = 0.0125, 0.034     # the small blades: parallel copper slats


def slat(apex):
    """Parallel-sided strip with a pointed tip, footed on RB (as in the painting)."""
    ub = math.sqrt(RB * RB - SLAT_W * SLAT_W)
    return [(apex, 0.0), (apex - SLAT_TIP, SLAT_W), (ub, SLAT_W)] + arc((ub, SLAT_W), (ub, -SLAT_W)) +         [(ub, -SLAT_W), (apex - SLAT_TIP, -SLAT_W)]


for layer, (rep, apex, half, ze, zr, matname, kind) in enumerate(BLADES):
    s = math.tan(math.radians(half))
    if kind == "slat":
        for deg in d4(rep):
            th = math.radians(deg)
            H = lambda u, v, ze=ze, zr=zr: ze + (zr - ze) * (1 - min(abs(v) / SLAT_W, 1.0))
            nm = f"Slat_{int(round(deg * 10)):04d}"
            plate(nm, slat(apex), H, th, MAT[matname], bevel=0.0025)
            # the lit line along each slat
            ln = [(apex - SLAT_TIP - 0.004, 0.0), (apex - SLAT_TIP - 0.012, 0.0028),
                  (0.50, 0.0028), (0.50, 0.0), (0.50, -0.0028), (apex - SLAT_TIP - 0.012, -0.0028)]
            plate(nm + "_Line", ln, lambda u, v, zr=zr: zr + 0.0015, th, MAT["PaleGold"], bevel=0.0)
        continue
    for deg in d4(rep):
        if kind == "main" and deg in (90.0, 270.0):
            continue    # the JK's prongs stand there
        th = math.radians(deg)
        H = facet_fn(apex, s, ze, zr)
        nm = f"{kind.capitalize()}_{int(round(deg * 10)):04d}"
        pts = kite(apex, s)
        plate(nm, pts, H, th, MAT[matname])
        footprints.append((layer, deg, pts, H))
        if kind == "main":
            # raised inner panel, with its engraved line along one edge
            a2 = apex - RIM / math.sin(math.radians(half))
            ua = RB + 0.52 * (apex - RB)
            t = 0.25 * (apex - RB)
            # text runs parallel to the lower edge, between it and the chevron
            u0, u1 = RB + 0.40 * (apex - RB), a2 - 0.13
            gap = 0.010
            depth = 0.5 * s * (a2 - ua) * math.cos(math.radians(half))  # band half-height
            h_max = min(0.024, 2 * (depth - gap))
            um = (u0 + u1) / 2
            ev = -(s * (a2 - um))                       # the edge at um
            off = (h_max / 2 + gap) / math.cos(math.radians(half))
            centre = (um, ev + off)
            dirn = (1 / math.hypot(1, s), s / math.hypot(1, s))
            text = MAIN_TEXT[int(round(deg))]
            tf = text_uv_fn(th, centre, dirn, (u1 - u0) / dirn[0], text, h_max)
            HP = lambda u, v, H=H: H(u, v) + PANEL_LIFT
            plate(nm + "_Panel", kite(a2, s), HP, th, MAT["Gold"], text_uv=tf,
                  text_side=-1, line=text)
            HC = lambda u, v, H=H: H(u, v) + PANEL_LIFT + CHEV_LIFT
            plate(nm + "_Chevron", chevron(ua, ua - t, s), HC, th, MAT["Copper"])
            ub = RB + 0.22 * (apex - RB)
            plate(nm + "_Chevron2", chevron(ub, RB + 0.07 * (apex - RB), s), HC, th, MAT["PaleGold"])
        if kind == "gold":
            # the name plate near the ring, pointing out along the blade
            hw, tip_u, sh_u = 0.040, 0.585, 0.530
            ub, wb = math.sqrt(RB * RB - hw * hw), hw
            pts_p = [(tip_u, 0.0), (sh_u, hw), (ub, hw)] + arc((ub, hw), (ub, -hw)) + [(ub, -hw), (sh_u, -hw)]
            text = PLATE_TEXT[int(round(deg))]
            tf = text_uv_fn(th, ((ub + sh_u) / 2 + 0.010, 0.0), (1.0, 0.0), sh_u - ub - 0.035,
                            text, 0.030)
            # tilted down towards its point so it catches the light
            plate(nm + "_Plate", pts_p, lambda u, v: Z_PLATE - 0.12 * (u - RB), th, MAT["PaleGold"],
                  bevel=0.003, text_uv=tf, line=text)


def overlap_check_np():
    xs = np.linspace(-1.1, 1.1, 600)
    X, Y = np.meshgrid(xs, xs)
    R = np.hypot(X, Y)
    layers = {}
    for layer, deg, pts, H in footprints:
        th = math.radians(deg)
        U = X * math.cos(th) + Y * math.sin(th)
        V = -X * math.sin(th) + Y * math.cos(th)
        apex = pts[0][0]
        s = pts[1][1] / (apex - pts[1][0])
        inside = (np.abs(V) <= s * (apex - U)) & (R >= RB) & (U > 0)
        zz = np.full(X.shape, -1.0)
        zz[inside] = H(U[inside], V[inside])
        cur = layers.setdefault(layer, np.full(X.shape, -1.0))
        np.maximum(cur, zz, out=cur)
    keys = sorted(layers)
    bad = 0
    for i, lo in enumerate(keys):
        for hi in keys[i + 1:]:
            both = (layers[lo] >= 0) & (layers[hi] >= 0) & (R > RING[1] + 0.01)
            worse = both & (layers[lo] > layers[hi] - 0.0015)
            if worse.any():
                bad += int(worse.sum())
                rv = R[worse]
                print(f"SJKLOGO overlap: layer {lo} pokes through {hi} at {int(worse.sum())} px,"
                      f" worst {float((layers[lo] - layers[hi])[worse].max()):.4f},"
                      f" r {rv.min():.3f}..{np.percentile(rv, 90):.3f}..{rv.max():.3f}")
    print("SJKLOGO overlap check", "clean" if not bad else f"{bad} px")


overlap_check_np()


# ---------------------------------------------------------------------------
# Modelled steel (v2)
# ---------------------------------------------------------------------------
def prism(name, pts, z, mat, bevel=0.0, zs=None, uv=False):
    bm = bmesh.new()
    vs = [bm.verts.new((x, y, 0.0)) for x, y in pts]
    f = bm.faces.new(vs)
    r = bmesh.ops.extrude_face_region(bm, geom=[f])
    top = [e for e in r["geom"] if isinstance(e, bmesh.types.BMVert)]
    byk = {}
    for vt in top:
        k = min(range(len(pts)), key=lambda i: (pts[i][0] - vt.co.x) ** 2 + (pts[i][1] - vt.co.y) ** 2)
        vt.co.z = zs[k] if zs else z
        byk[k] = vt
    bm.faces.remove(f)
    if zs:
        n = len(pts)
        for k in range(n):
            if zs[k] < z - 1e-6:
                bmesh.ops.connect_verts(bm, verts=[byk[(k - 1) % n], byk[(k + 1) % n]])
    bmesh.ops.triangulate(bm, faces=[t for t in bm.faces if len(t.verts) > 4])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    if uv:   # the blade metals' layers: brushed along y, no engraving
        lb = bm.loops.layers.uv.new("Brush")
        lt = bm.loops.layers.uv.new("Text")
        for fc in bm.faces:
            for lp in fc.loops:
                lp[lb].uv = (lp.vert.co.y, lp.vert.co.x)
                lp[lt].uv = OUTSIDE
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    return mirror_z(finish(name, me, mat, smooth=False), bevel)


TIPZ = 0.016


def arm_pts(fam, c, xs, xe, w):
    line = (lambda x, k: x - k) if fam == "xy-" else (lambda x, k: -x + k)
    off = w * math.sqrt(2) / 2
    a, b = c - off, c + off
    pts = [(xs, line(xs, a)), (xe, line(xe, a)), (xe, line(xe, b)), (xs, line(xs, b))]
    area = sum(pts[j][0] * pts[(j + 1) % 4][1] - pts[(j + 1) % 4][0] * pts[j][1] for j in range(4))
    return pts[::-1] if area < 0 else pts


def solid(name, pts, z, zs=None):
    """A closed prism (no modifiers), for the boolean union of a letter."""
    bm = bmesh.new()
    n = len(pts)
    zs = zs or [z] * n
    top = [bm.verts.new((x, y, zs[k])) for k, (x, y) in enumerate(pts)]
    bot = [bm.verts.new((x, y, 0.0)) for x, y in pts]
    tf = bm.faces.new(top)
    bm.faces.new(bot[::-1])
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new((bot[i], bot[j], top[j], top[i]))
    # a dipped tip vertex: split the top so its slope is a clean triangle pair
    for k in range(n):
        if zs[k] < z - 1e-6:
            bmesh.ops.connect_verts(bm, verts=[top[(k - 1) % n], top[(k + 1) % n]])
    bmesh.ops.triangulate(bm, faces=[t for t in bm.faces if len(t.verts) > 4 and t is not tf])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new(name, me)
    col.objects.link(ob)
    return ob


def letter(name, base, ops, z, bevel=0.005, frame=0.0070, sink=0.0010):
    """The hidden JK: one letter = rail + arms fused into a single piece of
    metal (exact boolean union), then one continuous chamfered frame round a
    darker inset panel, like the painting's J and K."""
    for o in ops:
        m = base.modifiers.new("U", "BOOLEAN")
        m.operation, m.solver, m.object = "UNION", "EXACT", o
    dg = bpy.context.evaluated_depsgraph_get()
    me = bpy.data.meshes.new_from_object(base.evaluated_get(dg))
    for o in ops + [base]:
        old = o.data
        bpy.data.objects.remove(o)
        bpy.data.meshes.remove(old)
    bm = bmesh.new()
    bm.from_mesh(me)
    bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(0.5), verts=bm.verts[:], edges=bm.edges[:])
    drop_bottom(bm)
    tops = [f for f in bm.faces if f.normal.z > 0.999 and abs(f.calc_center_median().z - z) < 1e-5]
    bmesh.ops.inset_region(bm, faces=tops, thickness=frame, depth=-sink, use_even_offset=True)
    for f in bm.faces:
        f.material_index = 1 if f in tops else (2 if abs(f.normal.z) < 0.3 else 0)
    # big concave n-gons shade badly once bevelled: split them into triangles
    bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 4],
                          quad_method="BEAUTY", ngon_method="BEAUTY")
    bm.to_mesh(me)
    bm.free()
    me.materials.append(MAT_STEEL)
    me.materials.append(MAT_INSET)
    me.materials.append(MAT_WALL)
    for p in me.polygons:
        p.use_smooth = False
    ob = bpy.data.objects.new(name, me)
    col.objects.link(ob)
    ob = mirror_z(ob, bevel)
    ob.modifiers["Bevel"].harden_normals = False
    return ob


def drop_bottom(bm):
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.normal.z < -0.999 and
                               max(abs(v.co.z) for v in f.verts) < 1e-5], context="FACES")


# The sword's rails, measured from the painting (x of the right rail; y up).
# Top: full width up to 0.60, then a progressive point (steeper towards the
# tip) at 0.978. Bottom: full width under the ring, a shoulder step at -0.45,
# a slow taper to -0.73, then a steeper one to the rail points at -0.99, the
# inner edge leaning in along the gold lance.
RAIL_IN = [(-0.990, 0.014), (-0.735, GAP), (0.800, GAP), (0.978, 0.025)]
RAIL_OUT = [(-0.990, 0.014), (-0.930, 0.024), (-0.860, 0.033), (-0.730, 0.046), (-0.470, 0.057),
            (-0.430, OUTER), (0.600, OUTER), (0.660, 0.064), (0.720, 0.058), (0.800, 0.049),
            (0.890, 0.038), (0.978, 0.025)]
RAIL_Y = (RAIL_OUT[0][0], RAIL_OUT[-1][0])


def rail_solid(name, side, k_out, ztop, ztip, ramp=0.10):
    """A closed rail: a ladder of (inner, outer) pairs every ~0.01 in y, the
    outer edge at k_out of the way from the inner to the measured outline, the
    top flat at ztop and easing down to ztip over the last `ramp` at each end."""
    ys = sorted(set([y for y, _ in RAIL_IN + RAIL_OUT] +
                    list(np.round(np.arange(RAIL_Y[0], RAIL_Y[1], 0.01), 4))))
    ys = [y for y in ys if RAIL_Y[0] <= y <= RAIL_Y[1]]
    xi = np.interp(ys, *zip(*RAIL_IN))
    xo = xi + k_out * (np.interp(ys, *zip(*RAIL_OUT)) - xi)

    def zt(y):
        t = max(0.0, 1 - (y - RAIL_Y[0]) / ramp, 1 - (RAIL_Y[1] - y) / ramp)
        return ztop - (ztop - ztip) * t * t

    bm = bmesh.new()
    n = len(ys)
    I_t, O_t, I_b, O_b = [], [], [], []
    for k, y in enumerate(ys):
        z = zt(y)
        if k in (0, n - 1):           # the points: one vertex shared by both edges
            a = bm.verts.new((side * xi[k], y, z)); b = bm.verts.new((side * xi[k], y, 0.0))
            I_t.append(a); O_t.append(a); I_b.append(b); O_b.append(b)
        else:
            I_t.append(bm.verts.new((side * xi[k], y, z))); O_t.append(bm.verts.new((side * xo[k], y, z)))
            I_b.append(bm.verts.new((side * xi[k], y, 0.0))); O_b.append(bm.verts.new((side * xo[k], y, 0.0)))

    def face(vs):
        u = []
        for v in vs:
            if v not in u:
                u.append(v)
        if len(u) >= 3:
            bm.faces.new(u)

    for k in range(n - 1):
        face((I_t[k], O_t[k], O_t[k + 1], I_t[k + 1]))
        face((I_b[k + 1], O_b[k + 1], O_b[k], I_b[k]))
        face((I_b[k], I_t[k], I_t[k + 1], I_b[k + 1]))
        face((O_b[k + 1], O_t[k + 1], O_t[k], O_b[k]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new(name, me)
    col.objects.link(ob)
    return ob


for side, nm in ((-1, "J"), (1, "K")):
    base = rail_solid(f"Letter_{nm}", side, 1.0, Z_FLANGE, TIPZ)
    ops = [solid(f"Letter_{nm}_arm{i}", arm_pts(fam, c, side * (GAP + 0.006), xe, ARM_W), Z_FLANGE)
           for i, (fam, c, xe) in enumerate(ARMS) if (xe > 0) == (side > 0)]
    letter(f"Letter_{nm}", base, ops, Z_FLANGE)
    # the raised inner strip along the channel, following the same outline
    sp = rail_solid(f"Spine_{nm}", side, (SPINE - GAP) / (OUTER - GAP), Z_SPINE, TIPZ + 0.01)
    bm = bmesh.new()
    bm.from_mesh(sp.data)
    drop_bottom(bm)
    bm.to_mesh(sp.data)
    bm.free()
    for p in sp.data.polygons:
        p.use_smooth = False
    sp.data.materials.append(MAT_STEEL)
    mirror_z(sp, bevel=0.004)

prism("Readout", [(-GAP, SLOT_Y[0]), (GAP, SLOT_Y[0]), (GAP, SLOT_Y[1]), (-GAP, SLOT_Y[1])],
      Z_SLOT, MAT_SLOT)


# --- the readout's lights --------------------------------------------------
SEG7 = {"0": "abcdef", "1": "bc", "2": "abged", "3": "abgcd", "4": "fgbc", "5": "afgcd",
        "6": "afgedc", "7": "abc", "8": "abcdefg", "9": "abcdfg", "-": "g"}
SEG_XY = {"a": (0, 1, 1, 1), "b": (1, .5, 1, 1), "c": (1, 0, 1, .5), "d": (0, 0, 1, 0),
          "e": (0, 0, 0, .5), "f": (0, .5, 0, 1), "g": (0, .5, 1, .5)}


def digits(text, cy, h, w, t, gap):
    out = []
    x0 = -(len(text) * w + (len(text) - 1) * gap) / 2
    for n, ch in enumerate(text):
        ox, oy = x0 + n * (w + gap), cy - h / 2
        for sgm in SEG7[ch]:
            ax, ay, bx, by = SEG_XY[sgm]
            ax, bx, ay, by = ox + ax * w, ox + bx * w, oy + ay * h, oy + by * h
            if ay == by:
                out.append([(ax + t * .6, ay - t / 2), (bx - t * .6, ay - t / 2),
                            (bx - t * .6, ay + t / 2), (ax + t * .6, ay + t / 2)])
            else:
                out.append([(ax - t / 2, ay + t * .6), (ax + t / 2, ay + t * .6),
                            (ax + t / 2, by - t * .6), (ax - t / 2, by - t * .6)])
    return out


def rect(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


cyan = []
cyan += digits("299", 0.211, 0.016, 0.0072, 0.0016, 0.0030)
cyan += digits("5500", 0.186, 0.009, 0.0045, 0.0011, 0.0022)
cyan += digits("425", 0.152, 0.009, 0.0045, 0.0011, 0.0022)
cyan += digits("08", 0.118, 0.007, 0.0040, 0.0010, 0.0020)
cyan += [rect(-0.006, 0.0705, 0.006, 0.0735), rect(-0.004, 0.0445, -0.001, 0.0475),
         rect(0.001, 0.0445, 0.004, 0.0475), rect(-0.0025, -0.008, 0.0025, -0.005),
         rect(-0.002, -0.044, 0.002, -0.041), rect(-0.005, -0.060, 0.005, -0.057),
         rect(-0.0009, -0.183, 0.0009, -0.150)]
cyan += [disc(0, -0.196 - 0.012 * k, 0.0016, 6) for k in range(4)]
# upper window: a lit core line with cross ticks
cyan += [rect(-0.0017, 0.362, 0.0017, 0.552)]
cyan += [rect(-0.0075, y, 0.0075, y + 0.0024) for y in (0.402, 0.424, 0.446, 0.468, 0.490, 0.512)]
cyan += [rect(-0.005, 0.536, 0.005, 0.540)]
# under the ring: a cluster of bars and dots
for k in range(9):
    y = -0.462 - 0.0125 * k
    if k % 2 == 0:
        cyan.append(rect(-0.0085, y - 0.0035, 0.0085, y + 0.0035))
    else:
        cyan += [disc(-0.0125, y, 0.0018, 6), disc(0, y, 0.0024, 6), disc(0.0125, y, 0.0018, 6)]
slabs("ReadoutLights", cyan, Z_SLOT + 0.0012, MAT_CYAN, z0=Z_SLOT - 0.002)

# rail lights on both spines: a line, then dashes down to the ring
rails = []
for sg in (-1, 1):
    xc = sg * 0.0325
    rails.append(rect(xc - 0.0018, 0.400, xc + 0.0018, 0.556))
    rails += [rect(xc - 0.0018, y, xc + 0.0018, y + 0.006) for y in (0.338, 0.349, 0.360, 0.371, 0.382)]
slabs("RailLights", rails, Z_SPINE + 0.0012, MAT_CYAN, z0=Z_SPINE - 0.002)

# under the ring: a grille, then the gold point between the converging rails
slabs("Grille", [rect(-0.0175, y, 0.0175, y + 0.0035) for y in np.arange(-0.728, -0.600, 0.009)],
      Z_SLOT + 0.0025, MAT_INSET, z0=Z_SLOT - 0.002)
# the gold lance between the rails: long, ridged, pointed (local u runs down)
def lance_h(top, k=0.50):
    # sloping down towards the point, so its facets face the light from below
    return lambda u, v: top - k * abs(v) - 0.10 * (u - 0.735) - 1.0 * max(0.0, u - 0.90)


LANCE = [(0.735, 0.0), (0.735, 0.0205), (0.840, 0.0180), (0.930, 0.0100), (0.976, 0.0),
         (0.930, -0.0100), (0.840, -0.0180), (0.735, -0.0205)]
plate("GoldLance", LANCE, lance_h(Z_SPINE + 0.008), -math.pi / 2, MAT["Gold"], bevel=0.0025)
LANCE_IN = [(0.752, 0.0), (0.752, 0.0060), (0.860, 0.0050), (0.938, 0.0), (0.860, -0.0050),
            (0.752, -0.0060)]
plate("GoldLanceInset", LANCE_IN, lance_h(Z_SPINE + 0.0098), -math.pi / 2, MAT["PaleGold"],
      bevel=0.001)

bm = bmesh.new()
seg = 256
ang = [2 * math.pi * i / seg for i in range(seg)]
inner_t = [bm.verts.new((RING[0] * math.cos(t), RING[0] * math.sin(t), Z_RING)) for t in ang]
outer_t = [bm.verts.new((RING[1] * math.cos(t), RING[1] * math.sin(t), Z_RING)) for t in ang]
inner_b = [bm.verts.new((v.co.x, v.co.y, 0)) for v in inner_t]
outer_b = [bm.verts.new((v.co.x, v.co.y, 0)) for v in outer_t]
for i in range(seg):
    j = (i + 1) % seg
    bm.faces.new((inner_t[i], inner_t[j], outer_t[j], outer_t[i]))
    bm.faces.new((outer_t[i], outer_t[j], outer_b[j], outer_b[i]))
    bm.faces.new((inner_b[i], inner_b[j], inner_t[j], inner_t[i]))
bmesh.ops.recalc_face_normals(bm, faces=bm.faces[:])
me = bpy.data.meshes.new("SteelRing")
bm.to_mesh(me)
bm.free()
mirror_z(finish("SteelRing", me, MAT_STEEL), bevel=0.008)

# a polished bead along the ring's inner edge (the bright line in the painting)
bm = bmesh.new()
bmesh.ops.create_circle(bm, cap_ends=False, segments=10, radius=0.0042)
prof = [v.co.copy() for v in bm.verts]
bm.free()
BEAD = [(RING[0] + 0.001 + p.x, Z_RING - 0.010 + p.y, 0) for p in prof]
mirror_z(lathe("RingBead", BEAD + BEAD[:1], [MAT_BRIGHT], closed=True))

# ---------------------------------------------------------------------------
root = bpy.data.objects.new("SJK_Logo_Old", None)
col.objects.link(root)
for ob in col.objects:
    if ob is not root:
        ob.parent = root
root.rotation_euler = (math.radians(90), 0, 0)  # face -Y, Z up

for img in (img_atlas,):
    img.pack()
bpy.ops.wm.save_as_mainfile(filepath=str(DIR / "sjk_logo_old_3d_v4.blend"), compress=True)
dg = bpy.context.evaluated_depsgraph_get()
tris = sum(sum(len(p.vertices) - 2 for p in o.evaluated_get(dg).to_mesh().polygons)
           for o in col.objects if o.type == "MESH")
print("SJKLOGO objects", len(col.objects), "tris", tris)

# ---------------------------------------------------------------------------
if RENDER:
    world = bpy.data.worlds.new("World")
    scene.world = world
    world.use_nodes = True
    nt = world.node_tree
    Nd, Lk = nt.nodes, nt.links
    bg = Nd["Background"]
    tc = Nd.new("ShaderNodeTexCoord")
    sep = Nd.new("ShaderNodeSeparateXYZ")
    ramp = Nd.new("ShaderNodeValToRGB")
    cr = ramp.color_ramp
    cr.elements[0].position, cr.elements[0].color = 0.30, (0.004, 0.003, 0.002, 1)
    cr.elements[1].position, cr.elements[1].color = 0.95, (0.05, 0.06, 0.08, 1)
    cr.elements.new(0.52).color = (0.16, 0.085, 0.035, 1)
    Lk.new(tc.outputs["Generated"], sep.inputs[0])
    Lk.new(sep.outputs["Z"], ramp.inputs[0])
    Lk.new(ramp.outputs[0], bg.inputs["Color"])
    bg.inputs["Strength"].default_value = LIGHT["world"]
    bpy.ops.mesh.primitive_plane_add(size=40, location=(0, 6, 0), rotation=(math.radians(90), 0, 0))
    bd = bpy.context.active_object
    bd.name = "Backdrop"
    bm_, _n, _l, bb = new_mat("Backdrop")
    bb.inputs["Base Color"].default_value = (0.006, 0.0065, 0.008, 1)
    bb.inputs["Roughness"].default_value = 1.0
    bd.data.materials.append(bm_)
    for attr in ("visible_glossy", "visible_diffuse", "visible_shadow", "visible_transmission"):
        setattr(bd, attr, False)

    def aim(o, loc, target=(0, 0, 0)):
        o.location = loc
        o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()

    lights = {}

    def area(name, loc, energy, color, size):
        L = bpy.data.lights.new(name, "AREA")
        L.energy, L.color, L.size = energy, color, size
        o = bpy.data.objects.new(name, L)
        scene.collection.objects.link(o)
        aim(o, loc)
        lights[name] = o

    # Even, soft light from the front, as in the painting: one broad softbox
    # behind the camera and four dim ones round it, so every blade keeps its
    # own colour and no side burns white. The dish's ring is the hot light.
    area("Front", (0.0, -7.0, 0.6), LIGHT["front"], (1.0, 0.90, 0.76), 7.0)
    for name, loc in (("SoftL", (-4.5, -4.5, 1.5)), ("SoftR", (4.5, -4.5, 1.5)),
                      ("SoftT", (0.0, -4.5, 4.8)), ("SoftB", (0.0, -4.5, -4.0))):
        area(name, loc, LIGHT["soft"], (1.0, 0.86, 0.68), 4.0)
    # a gentle key from the upper left gives each blade a lit and a shaded facet
    area("Key", (-2.6, -5.0, 3.2), LIGHT["key"], (1.0, 0.90, 0.74), 2.5)
    area("Rim", (2.0, 3.0, 2.5), LIGHT["rim"], (1.0, 0.62, 0.35), 2.0)

    if CYCLES:
        scene.render.engine = "CYCLES"
        scene.cycles.samples = SAMPLES
        scene.cycles.use_denoising = True
        try:
            prefs = bpy.context.preferences.addons["cycles"].preferences
            prefs.compute_device_type = "OPTIX"
            prefs.get_devices()
            for d in prefs.devices:
                d.use = True
            scene.cycles.device = "GPU"
        except Exception as e:
            print("SJKLOGO gpu:", e)
    else:
        scene.render.engine = "BLENDER_EEVEE"
        try:
            scene.eevee.use_raytracing = True
            scene.eevee.taa_render_samples = 64
        except AttributeError:
            pass
    scene.view_settings.view_transform = "AgX"
    scene.view_settings.look = "AgX - Punchy"
    scene.view_settings.exposure = LIGHT["exposure"]
    try:
        tree = bpy.data.node_groups.new("Bloom", "CompositorNodeTree")
        scene.compositing_node_group = tree
        rl = tree.nodes.new("CompositorNodeRLayers")
        gl = tree.nodes.new("CompositorNodeGlare")
        out = tree.nodes.new("NodeGroupOutput")
        tree.interface.new_socket("Image", in_out="OUTPUT", socket_type="NodeSocketColor")
        for k, v in (("Type", "Bloom"), ("Quality", "High"), ("Threshold", 1.0),
                     ("Strength", 0.5), ("Size", 0.55)):
            if k in gl.inputs:
                gl.inputs[k].default_value = v
        tree.links.new(rl.outputs["Image"], gl.inputs["Image"])
        tree.links.new(gl.outputs["Image"], out.inputs[0])
    except Exception as e:
        print("SJKLOGO bloom skipped:", e)

    cam_data = bpy.data.cameras.new("Cam")
    cam = bpy.data.objects.new("Cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam

    def shoot(path, loc, ortho=None, lens=70, transparent=False, target=(0, 0, 0)):
        if ONLY and path.split(".")[0].split("_", 1)[1] not in ONLY:
            return
        aim(cam, loc, target)
        cam_data.type = "ORTHO" if ortho else "PERSP"
        if ortho:
            cam_data.ortho_scale = ortho
        else:
            cam_data.lens = lens
        scene.render.resolution_x = scene.render.resolution_y = RES
        scene.render.film_transparent = transparent
        bpy.data.objects["Backdrop"].hide_render = transparent
        scene.render.filepath = str(DIR / path)
        bpy.ops.render.render(write_still=True)

    if "layers" in argv:
        # The game menu's layers, straight on, so it can move their parts:
        #   layer_body    the star and the dish without what turns, transparent
        #   layer_top     the sword (its lights dark), the band's brackets, transparent
        #   layer_cyan    the sword's lights alone, with a little bloom, as light
        #   layer_glow    the bloom of body and top (bloomed minus plain), as light
        #   ring_ticks, ring_dots, ring_neon   the dish's turning rings as light,
        #                 framed on the dish only (RING_SPAN), the neon with its bloom
        # "As light" is opaque on black: premultiplied colour the menu adds.
        RING_SPAN = 0.68
        parts = {
            "top": lambda n: n.startswith(("Letter_", "Spine_", "Readout", "Grille", "GoldLance",
                                           "Brackets", "BracketBolts")) and n != "ReadoutLights",
            "cyan": lambda n: n in ("ReadoutLights", "RailLights"),
            "ticks": lambda n: n == "TickRing",
            "dots": lambda n: n == "GlowDots",
            "neon": lambda n: n.startswith("NeonArc_") or n == "GlowStars",
        }
        moving = ("cyan", "ticks", "dots", "neon")

        def part(name):
            return next((k for k, f in parts.items() if f(name)), "body")

        meshes = [o for o in col.objects if o.type == "MESH" and o.name != "GlowRing"]

        def show(visible, gone=()):
            """Camera sees only the parts in `visible`; the parts in `gone`
            are not rendered at all (no light, no shadow)."""
            for o in meshes:
                k = part(o.name)
                o.visible_camera = k in visible
                o.hide_render = k in gone

        def compositor(kind, size=0.55, threshold=1.0, strength=0.5):
            """None, "light" (bloomed, opaque) or "bloom" (bloomed minus plain, opaque)."""
            if kind is None:
                scene.compositing_node_group = None
                return
            tree = bpy.data.node_groups.new("Layer", "CompositorNodeTree")
            rl = tree.nodes.new("CompositorNodeRLayers")
            gl = tree.nodes.new("CompositorNodeGlare")
            out = tree.nodes.new("NodeGroupOutput")
            tree.interface.new_socket("Image", in_out="OUTPUT", socket_type="NodeSocketColor")
            for k, v in (("Type", "Bloom"), ("Quality", "High"), ("Threshold", threshold),
                         ("Strength", strength), ("Size", size)):
                if k in gl.inputs:
                    gl.inputs[k].default_value = v
            tree.links.new(rl.outputs["Image"], gl.inputs["Image"])
            src = gl.outputs["Image"]
            if kind == "bloom":
                mix = tree.nodes.new("ShaderNodeMix")
                mix.data_type, mix.blend_type, mix.clamp_result = "RGBA", "SUBTRACT", True
                mix.inputs["Factor"].default_value = 1.0
                tree.links.new(src, mix.inputs[6])
                tree.links.new(rl.outputs["Image"], mix.inputs[7])
                src = mix.outputs[2]
            sa = tree.nodes.new("CompositorNodeSetAlpha")
            try:
                sa.mode = "REPLACE_ALPHA"
            except Exception:
                sa.inputs["Type"].default_value = "Replace Alpha"
            sa.inputs["Alpha"].default_value = 1.0
            tree.links.new(src, sa.inputs["Image"])
            tree.links.new(sa.outputs["Image"], out.inputs[0])
            scene.compositing_node_group = tree

        def layer(name, span, res):
            aim(cam, (0, -6, 0))
            cam_data.type, cam_data.ortho_scale = "ORTHO", span
            scene.render.resolution_x = scene.render.resolution_y = res
            scene.render.film_transparent = True
            bpy.data.objects["Backdrop"].hide_render = True
            scene.render.filepath = str(DIR / f"{name}.png")
            bpy.ops.render.render(write_still=True)

        # The body keeps the light of the whole ring and the sword's shadow.
        show({"body"}, gone=("cyan", "ticks", "dots", "neon"))
        compositor(None)
        layer("layer_body", 2.2, RES)
        show({"top"}, gone=("cyan", "ticks", "dots", "neon"))
        layer("layer_top", 2.2, RES)
        show({"body", "top"}, gone=moving)
        compositor("bloom", size=0.6, threshold=1.4, strength=0.7)
        layer("layer_glow", 2.2, RES // 2)
        show({"cyan"})
        compositor("light", size=0.12, threshold=0.6, strength=0.5)
        layer("layer_cyan", 2.2, RES)
        # The rings are pure light: the Standard view keeps their orange
        # saturated where AgX would bleach it towards pink and white.
        scene.view_settings.view_transform, scene.view_settings.look = "Standard", "None"
        scene.view_settings.exposure = 0.0
        strength = lambda m, v: m.node_tree.nodes["Principled BSDF"].inputs["Emission Strength"]
        for m, v in ((MAT_DOT, 1.4), (MAT_GLOW, 0.85), (MAT_STAR, 2.0)):
            strength(m, v).default_value = v
        for name in ("ticks", "dots"):
            show({name})
            compositor("light", size=0.3, threshold=4.0, strength=0.0)
            layer(f"ring_{name}", RING_SPAN, RES // 2)
        show({"neon"})
        compositor("light", size=0.2, threshold=0.5, strength=0.55)
        layer("ring_neon", RING_SPAN, RES // 2)
        print("SJKLOGO layers")
        ONLY = ["(layers only)"]

    shoot("v4_front.png", (0, -6, 0), ortho=2.2, transparent=True)
    shoot("v4_hero.png", (-3.0, -4.2, 1.1), lens=88)
    shoot("v4_jk.png", (-0.9, -2.2, 0.35), lens=85, target=(0, 0, -0.02))
    shoot("v4_core.png", (-0.35, -2.4, 0.25), lens=120, target=(0, 0, 0))
    shoot("v4_bottom.png", (-0.7, -1.7, -1.0), lens=90, target=(0, 0, -0.62))
    shoot("v4_gold.png", (-1.6, -1.7, 0.5), lens=85, target=(-0.6, 0, 0.02))
    shoot("v4_text.png", (-0.55, -1.6, 0.05), lens=100, target=(-0.62, 0, -0.06))
    shoot("v4_back.png", (1.2, 5.5, 0.8), lens=80)
    shoot("v4_edge.png", (-5.6, -1.6, 0.4), lens=80)
    print("SJKLOGO rendered")
