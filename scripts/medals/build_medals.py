"""Build the SJK medals as 3D models (Sol's request, 10/12/2026: "remake the medals into
3d models, with better effects too").

Run headless with Blender 4.1 or later (5.3 used):

    blender -b --factory-startup --python scripts/medals/build_medals.py -- crates/sjk-viewer/assets/medals/models

For every medal of the client's catalogue (`crates/sjk-viewer/src/medals.rs`) it builds
the whole medal from Blender primitives and modifiers, the shapes of the 2D art they
replace kept: the ribbon as a gently curved cloth strip with its stripes, the bar it
hangs from, the bail, and the medallion with bevelled relief and its emblem raised
from the face:

- early_tester: a bronze cog round a steel cog, a lightsaber hilt across it whose
  emitter is lit, a short flame of blade leaving it, on a hazard-striped ribbon;
- early_contributor: a silver hexagon in its chamfered frame, a circuit tree in relief
  whose traces and nodes glow cyan;
- bug_hunter: a gunmetal ring with four lugs round a dark green glass, a glowing green
  crosshair and a bug in relief;
- supporter: a gold and steel sixteen-point star round a glowing amber gem;
- videographer: the same star round a cyan gem carrying a film camera in relief.

Each medal is written as `<id>.medal`, the client's own small mesh format
(`crates/sjk-viewer/src/medals/model.rs` reads it), little-endian:

    b"SJKM", u32 version (1), u32 vertex count, u32 index count,
    vertices: f32 x, y, z; i8 normal x, y, z, u8 part;
              u8 base r, g, b (sRGB), u8 occlusion (baked here by casting rays);
              u8 metallic, roughness, emission, kind;
              f16 u, v
    indices: u16 each, three per triangle (a medal stays under 65536 vertices).

Model space: x right, y up, z towards the viewer, the medallion's middle at the origin
and its radius 1; `part` is 0 for the ribbon and its bar, 1 for the medallion and 2 for
its bail and the ribbon's loop through it (which turn with the medallion; the client
turns them apart from the ribbon, and leaves the ribbon and the bail out of the small
medallion pictures). `kind` is 0 metal or enamel, 1 cloth (the shader
ribs it along v), 2 glass (a clear coat over a dark ground). The colours, metals and
emissions are the MATERIALS table; the ribbons' stripes copy `medals.rs`'s ribbon
tables (a client test checks they agree).

The output is deterministic: the same Blender gives the same bytes.
"""

import math
import os
import struct
import sys

import bmesh
import bpy
from mathutils import Matrix, Vector

# ---------------------------------------------------------------------------
# Materials: base colour (sRGB hex), metallic, roughness, emission (0..1, the shader
# scales it), kind (0 metal/enamel, 1 cloth, 2 glass).
# ---------------------------------------------------------------------------

MATERIALS = {
    "bronze": (0xD09A50, 1.0, 0.30, 0.0, 0),
    "bronze_dark": (0x6E4C28, 1.0, 0.44, 0.0, 0),
    "steel": (0xDDE2EA, 1.0, 0.22, 0.0, 0),
    "steel_brushed": (0xB9C3CE, 1.0, 0.30, 0.0, 0),
    "gunmetal": (0x5C626C, 1.0, 0.32, 0.0, 0),
    "gunmetal_dark": (0x373B42, 1.0, 0.40, 0.0, 0),
    "grip": (0x1E2126, 0.6, 0.55, 0.0, 0),
    "gold": (0xF4C45A, 1.0, 0.22, 0.0, 0),
    "star_steel": (0xAEB6C2, 1.0, 0.26, 0.0, 0),
    # glass: metallic 1 marks a flat pane, which the client shades as a low dome
    "glass_green": (0x0A6A2C, 1.0, 0.06, 0.11, 2),
    "bug": (0x06110A, 0.3, 0.40, 0.0, 0),
    "glow_green": (0x38FF6A, 0.0, 0.5, 0.45, 0),
    "glow_cyan": (0x40D4FF, 0.0, 0.3, 0.34, 0),
    "trace_cyan": (0x3CCFFF, 0.0, 0.35, 0.6, 0),
    "glow_orange": (0xFF6A10, 0.0, 0.3, 0.5, 0),
    "glow_blade": (0xFFD890, 0.0, 0.3, 0.8, 0),
    "gem_amber": (0xE85A06, 0.0, 0.05, 0.28, 2),
    "gem_cyan": (0x0898E0, 0.0, 0.05, 0.3, 2),
    "camera": (0x0E1A24, 0.6, 0.36, 0.0, 0),
}

# The ribbons: base colour and stripes (start, width, colour), shares of the width;
# `medals.rs`'s TESTER, CONTRIBUTOR, BUG_HUNTER, SUPPORTER and VIDEOGRAPHER.
BLACK = 0x1A1A1A
RIBBON_GOLD = 0xE8B84A
RIBBONS = {
    "early_tester": (0xE8A13A, [(0.22, 0.07, BLACK), (0.465, 0.07, BLACK), (0.71, 0.07, BLACK)]),
    "early_contributor": (0x1F2E66, [(0.45, 0.1, 0xE8ECF2)]),
    "bug_hunter": (0x1E9E6E, [(0.0, 0.13, BLACK), (0.87, 0.13, BLACK)]),
    "supporter": (0x8A1538, [(0.0, 0.1, RIBBON_GOLD), (0.9, 0.1, RIBBON_GOLD)]),
    "videographer": (
        0x1C46AA,
        [(0.0, 0.1, RIBBON_GOLD), (0.45, 0.1, 0x46C8FF), (0.9, 0.1, RIBBON_GOLD)],
    ),
}
# Ribbons whose stripes run diagonally, as hazard tape (the 2D art's look): the
# period (model units along x + y) and the dark stripes' share of it. The colours are
# still the table's; the scoreboard's flat bar keeps the table's upright stripes.
DIAGONAL = {"early_tester": (0.30, 0.42)}
# The bar the ribbon hangs from.
BARS = {
    "early_tester": "gunmetal",
    "early_contributor": "gunmetal",
    "bug_hunter": "gunmetal",
    "supporter": "gold",
    "videographer": "gold",
}
# The bail's metal, the medallion's.
BAILS = {
    "early_tester": "bronze",
    "early_contributor": "steel",
    "bug_hunter": "gunmetal",
    "supporter": "gold",
    "videographer": "gold",
}

# Ribbon shape: half its width, its top, where it starts to taper, and its foot (the
# loop through the bail) with that foot's half width.
RIBBON_HALF = 0.56
RIBBON_TOP = 2.16
RIBBON_TAPER = 1.62
RIBBON_FOOT = 1.16
RIBBON_FOOT_HALF = 0.16
BAIL_Y = 1.07

# ---------------------------------------------------------------------------
# Scene helpers.
# ---------------------------------------------------------------------------


def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def material_slot(obj, name):
    """Give `obj` the material `name` (made once), returning its slot index."""
    mat = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    for index, slot in enumerate(obj.data.materials):
        if slot == mat:
            return index
    obj.data.materials.append(mat)
    return len(obj.data.materials) - 1


def new_object(name, mesh, material, part):
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    material_slot(obj, material)
    obj["part"] = part
    return obj


def polygon_solid(name, outline, z0, z1, material, part, holes=(), bevel=0.0, segments=3,
                  bevel_angle=50.0):
    """A solid from a 2D `outline` (counter-clockwise points) with optional `holes`
    (clockwise), between z0 and z1, its edges bevelled by `bevel`."""
    bm = bmesh.new()
    loops = [outline, *holes]
    edges = []
    for loop in loops:
        verts = [bm.verts.new((x, y, z0)) for x, y in loop]
        for a, b in zip(verts, verts[1:] + verts[:1]):
            edges.append(bm.edges.new((a, b)))
    faces = bmesh.ops.triangle_fill(bm, use_beauty=True, use_dissolve=False, edges=edges)
    face_list = [f for f in faces["geom"] if isinstance(f, bmesh.types.BMFace)]
    for face in face_list:
        if face.normal.z > 0:
            face.normal_flip()
    bmesh.ops.dissolve_limit(bm, angle_limit=0.01, verts=bm.verts, edges=bm.edges)
    extruded = bmesh.ops.extrude_face_region(bm, geom=list(bm.faces))
    moved = [v for v in extruded["geom"] if isinstance(v, bmesh.types.BMVert)]
    bmesh.ops.translate(bm, verts=moved, vec=(0, 0, z1 - z0))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = new_object(name, mesh, material, part)
    if bevel > 0:
        mod = obj.modifiers.new("bevel", "BEVEL")
        mod.width = bevel
        mod.segments = segments
        mod.limit_method = "ANGLE"
        mod.angle_limit = math.radians(bevel_angle)
        mod.harden_normals = False
        mod.profile = 0.5
    return obj


def circle(radius, count, start=0.0, centre=(0.0, 0.0)):
    return [
        (centre[0] + radius * math.cos(start + math.tau * i / count),
         centre[1] + radius * math.sin(start + math.tau * i / count))
        for i in range(count)
    ]


def reverse(points):
    return list(reversed(points))


def regular(radius, sides, start):
    return circle(radius, sides, start)


def gear(outer, root, teeth, tip_share=0.36, base_share=0.56, steps=4):
    """A cog's outline: `teeth` trapezoid teeth from `root` to `outer`."""
    points = []
    pitch = math.tau / teeth
    for i in range(teeth):
        a = i * pitch
        base_half = pitch * base_share * 0.5
        tip_half = pitch * tip_share * 0.5
        # root arc from the previous tooth to this one
        gap_from = a - pitch + base_half
        gap_to = a - base_half
        for s in range(steps + 1):
            t = gap_from + (gap_to - gap_from) * s / steps
            points.append((root * math.cos(t), root * math.sin(t)))
        for t in (a - tip_half, a + tip_half):
            points.append((outer * math.cos(t), outer * math.sin(t)))
    # the last point of the loop duplicates the first root point: drop it
    clean = []
    for p in points:
        if not clean or (abs(clean[-1][0] - p[0]) + abs(clean[-1][1] - p[1])) > 1e-6:
            clean.append(p)
    if (abs(clean[0][0] - clean[-1][0]) + abs(clean[0][1] - clean[-1][1])) < 1e-6:
        clean.pop()
    return clean


def lathe(name, profile, axis_from, axis_to, material, part, segments=32, z=0.0):
    """A solid of revolution: `profile` is (along, radius) pairs from 0 to 1 along the
    axis from `axis_from` to `axis_to` (2D points in the medal's plane, at height z)."""
    bm = bmesh.new()
    rings = []
    for along, radius in profile:
        ring = []
        for s in range(segments):
            angle = math.tau * s / segments
            ring.append(bm.verts.new((along, radius * math.cos(angle), radius * math.sin(angle))))
        rings.append(ring)
    for r0, r1 in zip(rings, rings[1:]):
        for s in range(segments):
            a, b = r0[s], r0[(s + 1) % segments]
            c, d = r1[(s + 1) % segments], r1[s]
            bm.faces.new((a, b, c, d))
    bm.faces.new(list(reversed(rings[0])))
    bm.faces.new(rings[-1])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = new_object(name, mesh, material, part)
    start = Vector((axis_from[0], axis_from[1], z))
    end = Vector((axis_to[0], axis_to[1], z))
    direction = end - start
    length = direction.length
    rotation = Vector((1, 0, 0)).rotation_difference(direction.normalized())
    obj.matrix_world = (
        Matrix.Translation(start) @ rotation.to_matrix().to_4x4() @ Matrix.Diagonal((length, 1, 1, 1))
    )
    return obj


def torus(name, major, minor, centre, material, part, major_segments=48, minor_segments=12,
          squash=1.0, axis="Z"):
    bpy.ops.mesh.primitive_torus_add(
        major_radius=major, minor_radius=minor, major_segments=major_segments,
        minor_segments=minor_segments, location=centre,
    )
    obj = bpy.context.active_object
    obj.name = name
    if axis == "Y":
        obj.rotation_euler = (math.radians(90), 0, 0)
    obj.scale = (1, 1, squash) if axis == "Z" else (1, squash, 1)
    material_slot(obj, material)
    obj["part"] = part
    return obj


def ellipsoid(name, centre, radii, material, part, segments=24, rings=12, angle=0.0):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=segments, ring_count=rings, radius=1.0,
                                         location=centre)
    obj = bpy.context.active_object
    obj.name = name
    obj.scale = radii
    obj.rotation_euler = (0, 0, angle)
    material_slot(obj, material)
    obj["part"] = part
    return obj


def tube(name, points, radius, material, part, z, flat=1.0, resolution=4):
    """A round tube along a 2D polyline at height z (a curve with a bevel)."""
    curve = bpy.data.curves.new(name, "CURVE")
    curve.dimensions = "3D"
    curve.bevel_depth = radius
    curve.bevel_resolution = 2
    curve.use_fill_caps = True
    spline = curve.splines.new("POLY")
    spline.points.add(len(points) - 1)
    for p, (x, y) in zip(spline.points, points):
        p.co = (x, y, z, 1.0)
    obj = bpy.data.objects.new(name, curve)
    bpy.context.scene.collection.objects.link(obj)
    obj.scale = (1, 1, flat)
    mat = bpy.data.materials.get(material) or bpy.data.materials.new(material)
    curve.materials.append(mat)
    obj["part"] = part
    return obj


def box(name, centre, size, material, part, angle=0.0, bevel=0.0, segments=2):
    half = [s * 0.5 for s in size]
    outline = [(-half[0], -half[1]), (half[0], -half[1]), (half[0], half[1]), (-half[0], half[1])]
    cos, sin = math.cos(angle), math.sin(angle)
    outline = [(centre[0] + x * cos - y * sin, centre[1] + x * sin + y * cos) for x, y in outline]
    return polygon_solid(name, outline, centre[2] - half[2], centre[2] + half[2], material, part,
                         bevel=bevel, segments=segments)


def disc(name, radius, z0, z1, material, part, centre=(0.0, 0.0), segments=64, bevel=0.0,
         hole=0.0, bevel_segments=3):
    outline = circle(radius, segments, centre=centre)
    holes = [reverse(circle(hole, segments, centre=centre))] if hole > 0 else []
    return polygon_solid(name, outline, z0, z1, material, part, holes=holes, bevel=bevel,
                         segments=bevel_segments)


# ---------------------------------------------------------------------------
# The parts every medal shares: ribbon, bar and bail.
# ---------------------------------------------------------------------------


def ribbon_half(y):
    if y >= RIBBON_TAPER:
        return RIBBON_HALF
    t = (RIBBON_TAPER - y) / (RIBBON_TAPER - RIBBON_FOOT)
    t = min(max(t, 0.0), 1.0)
    # eased so the taper curves into the loop
    eased = t * t * (3 - 2 * t)
    return RIBBON_HALF + (RIBBON_FOOT_HALF - RIBBON_HALF) * eased


def ribbon(medal_id):
    """The cloth strip: columns split at every stripe edge, each quad coloured by the
    stripe its middle is in, bulging gently towards the viewer and folding back at
    its foot into the bail."""
    base, stripes = RIBBONS[medal_id]
    cuts = {0.0, 1.0}
    for at, width, _ in stripes:
        cuts.add(round(at, 4))
        cuts.add(round(min(at + width, 1.0), 4))
    columns = sorted(cuts)
    us = []
    for a, b in zip(columns, columns[1:]):
        steps = max(1, int(math.ceil((b - a) / 0.05)))
        for s in range(steps):
            us.append(a + (b - a) * s / steps)
    us.append(1.0)
    rows = 26
    ys = [RIBBON_TOP - (RIBBON_TOP - RIBBON_FOOT) * r / rows for r in range(rows + 1)]

    def colour_at(u):
        for at, width, colour in stripes:
            if at <= u <= at + width:
                return colour
        return base

    def mat_for(colour):
        name = f"cloth_{colour:06X}"
        if name not in MATERIALS:
            MATERIALS[name] = (colour, 0.0, 0.72, 0.0, 1)
        return name

    bm = bmesh.new()
    uv_layer = bm.loops.layers.uv.new("uv")
    grid = []
    for y in ys:
        half = ribbon_half(y)
        row = []
        for u in us:
            x = -half + 2 * half * u
            # bulge across, a slight sag lengthwise, and the fold back at the foot
            bulge = 0.08 * math.sin(math.pi * u)
            fold = -0.10 * max(0.0, (RIBBON_TAPER - y) / (RIBBON_TAPER - RIBBON_FOOT)) ** 2
            z = 0.06 + bulge + fold + 0.012 * math.sin(y * 7.0 + u * 2.0)
            row.append((bm.verts.new((x, y, z)), u, (RIBBON_TOP - y) / (RIBBON_TOP - RIBBON_FOOT)))
        grid.append(row)
    for r in range(rows):
        for c in range(len(us) - 1):
            a, b = grid[r][c], grid[r][c + 1]
            d, e = grid[r + 1][c], grid[r + 1][c + 1]
            face = bm.faces.new((d[0], e[0], b[0], a[0]))
            for loop, (_, u, v) in zip(face.loops, (d, e, b, a)):
                loop[uv_layer].uv = (u, v)
    period, dark = DIAGONAL.get(medal_id, (None, 0.0))
    if period:
        # cut along the slanted stripes' edges
        low = -RIBBON_HALF + RIBBON_FOOT - 0.2
        high = RIBBON_HALF + RIBBON_TOP + 0.2
        k = math.floor(low / period)
        while k * period < high:
            for edge in (0.0, dark * period):
                c = k * period + edge
                geom = list(bm.verts) + list(bm.edges) + list(bm.faces)
                bmesh.ops.bisect_plane(bm, geom=geom, dist=1e-6,
                                       plane_co=(c / 2, c / 2, 0.0), plane_no=(1.0, 1.0, 0.0))
            k += 1
    names = []
    for face in bm.faces:
        centre = face.calc_center_median()
        if period:
            share = ((centre.x + centre.y) / period) % 1.0
            colour = stripes[0][2] if share < dark else base
        else:
            u = sum(loop[uv_layer].uv[0] for loop in face.loops) / len(face.loops)
            colour = colour_at(u)
        name = mat_for(colour)
        if name not in names:
            names.append(name)
        face.material_index = names.index(name)
        face.smooth = True
    # a back so it is solid from behind as it turns
    front = list(bm.faces)
    back = bmesh.ops.duplicate(bm, geom=front)
    back_faces = [g for g in back["geom"] if isinstance(g, bmesh.types.BMFace)]
    back_verts = [g for g in back["geom"] if isinstance(g, bmesh.types.BMVert)]
    bmesh.ops.translate(bm, verts=back_verts, vec=(0, 0, -0.03))
    bmesh.ops.reverse_faces(bm, faces=back_faces)
    obj_mesh = bpy.data.meshes.new(f"{medal_id}_ribbon")
    bm.to_mesh(obj_mesh)
    bm.free()
    obj = bpy.data.objects.new(f"{medal_id}_ribbon", obj_mesh)
    bpy.context.scene.collection.objects.link(obj)
    obj["part"] = 0
    for name in names:
        material_slot(obj, name)
    # the bar at the top
    bar = BARS[medal_id]
    lathe(f"{medal_id}_bar", [(0.0, 0.0), (0.0, 0.05), (0.02, 0.07), (0.98, 0.07), (1.0, 0.05),
                              (1.0, 0.0)],
          (-RIBBON_HALF - 0.09, RIBBON_TOP + 0.02), (RIBBON_HALF + 0.09, RIBBON_TOP + 0.02), bar, 0,
          z=0.07)
    for sign in (-1, 1):
        ellipsoid(f"{medal_id}_finial{sign}", (sign * (RIBBON_HALF + 0.1), RIBBON_TOP + 0.02, 0.07),
                  (0.05, 0.085, 0.085), bar, 0, segments=20, rings=10)
    # the bail and the ribbon's loop through it
    torus(f"{medal_id}_bail", 0.085, 0.028, (0.0, BAIL_Y, 0.03), BAILS[medal_id], 2, axis="Z",
          squash=1.0)
    lathe(f"{medal_id}_loop", [(0.0, 0.0), (0.0, 0.03), (0.08, 0.035), (0.92, 0.035), (1.0, 0.03),
                               (1.0, 0.0)],
          (-RIBBON_FOOT_HALF - 0.01, RIBBON_FOOT + 0.01), (RIBBON_FOOT_HALF + 0.01, RIBBON_FOOT + 0.01),
          BAILS[medal_id], 2, z=0.02, segments=16)
    # the bail's stem down into the medallion
    box(f"{medal_id}_stem", (0.0, 1.0, 0.0), (0.09, 0.12, 0.08), BAILS[medal_id], 2, bevel=0.02)


# ---------------------------------------------------------------------------
# The medallions.
# ---------------------------------------------------------------------------


def tester():
    polygon_solid("cog", gear(1.0, 0.86, 12), -0.10, 0.10, "bronze", 1,
                  holes=[reverse(circle(0.66, 96))], bevel=0.035)
    disc("rim", 0.82, -0.08, 0.13, "bronze", 1, hole=0.69, bevel=0.025)
    disc("face", 0.70, -0.08, 0.03, "bronze_dark", 1, segments=96)
    polygon_solid("inner_cog", gear(0.62, 0.53, 10, 0.4, 0.6), 0.03, 0.12, "steel_brushed", 1,
                  holes=[reverse(circle(0.40, 80))], bevel=0.022)
    disc("hub", 0.40, 0.03, 0.07, "bronze", 1, bevel=0.015, segments=80)
    disc("hub_ring", 0.18, 0.07, 0.10, "gunmetal", 1, hole=0.12, bevel=0.012)
    # the lightsaber hilt across it, lower left to upper right, its emitter lit
    start, end = (-0.66, -0.56), (0.42, 0.40)
    profile = [
        (0.00, 0.050), (0.03, 0.070), (0.08, 0.072), (0.10, 0.060),  # pommel
        (0.12, 0.062), (0.15, 0.058), (0.18, 0.062), (0.21, 0.058), (0.24, 0.062),
        (0.27, 0.058), (0.30, 0.062), (0.33, 0.058), (0.36, 0.062),  # grip ridges
        (0.40, 0.066), (0.58, 0.066), (0.60, 0.072), (0.70, 0.072),  # body
        (0.72, 0.066), (0.80, 0.066), (0.84, 0.084), (0.97, 0.092), (1.00, 0.080),  # emitter
    ]
    # a chunky hilt, as the 2D art's
    thick = 1.4
    profile = [(along_share, radius * thick) for along_share, radius in profile]
    lathe("hilt", profile, start, end, "steel", 1, segments=28, z=0.22)
    # the grip's dark wrap and the activation box
    direction = Vector((end[0] - start[0], end[1] - start[1]))
    length = direction.length
    direction.normalize()

    def along(share):
        return (start[0] + direction.x * length * share, start[1] + direction.y * length * share)

    lathe("grip", [(0.0, 0.0), (0.0, 0.064 * thick), (1.0, 0.064 * thick), (1.0, 0.0)], along(0.115),
          along(0.37), "grip", 1, segments=24, z=0.22)
    angle = math.atan2(direction.y, direction.x)
    middle = along(0.5)
    box("switch", (middle[0], middle[1], 0.31), (0.12, 0.06, 0.05), "gunmetal_dark", 1,
        angle=angle, bevel=0.012)
    # the lit emitter and a short spark of blade
    tip = along(1.0)
    lathe("emitter_glow", [(0.0, 0.0), (0.0, 0.062 * thick), (1.0, 0.062 * thick), (1.0, 0.0)],
          along(0.985), (tip[0] + direction.x * 0.02, tip[1] + direction.y * 0.02), "glow_orange", 1,
          segments=24, z=0.22)
    # the lit blade leaving it: a white-hot root inside an orange flame that thins out
    core_end = (tip[0] + direction.x * 0.10, tip[1] + direction.y * 0.10)
    lathe("blade_core", [(0.0, 0.0), (0.0, 0.075), (0.6, 0.072), (1.0, 0.0)], tip, core_end,
          "glow_blade", 1, segments=20, z=0.22)
    blade_end = (tip[0] + direction.x * 0.42, tip[1] + direction.y * 0.42)
    lathe("blade", [(0.0, 0.0), (0.0, 0.070), (0.25, 0.076), (0.55, 0.058), (0.8, 0.034),
                    (1.0, 0.0)], tip, blade_end, "glow_orange", 1, segments=20, z=0.22)


def hexagon_outline(radius, inset=0.0):
    # pointy-top hexagon
    return regular(radius - inset, 6, math.pi / 2)


def contributor():
    polygon_solid("frame", hexagon_outline(1.0), -0.10, 0.13, "steel", 1,
                  holes=[reverse(hexagon_outline(0.80))], bevel=0.055, segments=2)
    polygon_solid("frame_lip", hexagon_outline(0.82), -0.08, 0.08, "steel_brushed", 1,
                  holes=[reverse(hexagon_outline(0.74))], bevel=0.02, segments=2)
    polygon_solid("panel", hexagon_outline(0.76), -0.08, 0.04, "steel_brushed", 1, bevel=0.01,
                  segments=1)
    # notches in the frame's flat sides
    for side in range(6):
        a = math.pi / 2 + math.tau * (side + 0.5) / 6
        r = 0.90 * math.cos(math.pi / 6)
        box(f"notch{side}", (r * math.cos(a), r * math.sin(a), 0.135), (0.05, 0.22, 0.03),
            "gunmetal", 1, angle=a, bevel=0.01)
    # the circuit tree: a trunk, branches out to ten glowing nodes
    nodes = [(-0.16, 0.58), (0.16, 0.58), (-0.31, 0.50), (0.31, 0.50), (-0.46, 0.36),
             (0.46, 0.36), (-0.55, 0.12), (0.55, 0.12), (-0.46, -0.12), (0.46, -0.12)]
    z = 0.05
    trace = 0.020
    flat = 0.6
    tube("trunk", [(0.0, -0.62), (0.0, 0.22)], 0.030, "trace_cyan", 1, z, flat)
    tube("trunk_l", [(-0.05, -0.62), (-0.05, -0.05), (-0.09, 0.06), (-0.09, 0.30), (-0.16, 0.40),
                     (-0.16, 0.58)], trace, "trace_cyan", 1, z, flat)
    tube("trunk_r", [(0.05, -0.62), (0.05, -0.05), (0.09, 0.06), (0.09, 0.30), (0.16, 0.40),
                     (0.16, 0.58)], trace, "trace_cyan", 1, z, flat)
    for sign in (-1, 1):
        s = sign
        tube(f"b1{s}", [(0.0, 0.10), (s * 0.18, 0.28), (s * 0.24, 0.43), (s * 0.31, 0.50)], trace,
             "trace_cyan", 1, z, flat)
        tube(f"b2{s}", [(0.0, -0.02), (s * 0.24, 0.20), (s * 0.40, 0.30), (s * 0.46, 0.36)], trace,
             "trace_cyan", 1, z, flat)
        tube(f"b3{s}", [(s * 0.05, -0.16), (s * 0.30, 0.02), (s * 0.48, 0.12), (s * 0.55, 0.12)],
             trace, "trace_cyan", 1, z, flat)
        tube(f"b4{s}", [(s * 0.05, -0.34), (s * 0.26, -0.20), (s * 0.40, -0.12), (s * 0.46, -0.12)],
             trace, "trace_cyan", 1, z, flat)
    tube("root", [(-0.20, -0.66), (0.20, -0.66)], trace, "trace_cyan", 1, z, flat)
    for index, (x, y) in enumerate(nodes):
        disc(f"node_ring{index}", 0.060, 0.03, 0.08, "steel", 1, centre=(x, y), segments=32,
             hole=0.040, bevel=0.008, bevel_segments=2)
        ellipsoid(f"node{index}", (x, y, 0.07), (0.044, 0.044, 0.026), "glow_cyan", 1, segments=20,
                  rings=10)


def bug_hunter():
    disc("ring", 1.0, -0.10, 0.12, "gunmetal", 1, hole=0.80, bevel=0.035, segments=128)
    disc("ring_inner", 0.84, -0.08, 0.07, "gunmetal_dark", 1, hole=0.78, bevel=0.012,
         segments=128)
    for i in range(4):
        a = math.pi / 4 + i * math.pi / 2
        r = 0.92
        box(f"lug{i}", (r * math.cos(a), r * math.sin(a), 0.05), (0.18, 0.30, 0.25), "gunmetal", 1,
            angle=a, bevel=0.04, segments=3)
    disc("glass", 0.80, -0.08, 0.0, "glass_green", 1, segments=128)
    # the glowing crosshair
    z0, z1 = 0.0, 0.025
    disc("reticle", 0.62, z0, z1, "glow_green", 1, hole=0.585, segments=128)
    disc("reticle_in", 0.20, z0, z1, "glow_green", 1, hole=0.185, segments=64)
    for i in range(4):
        a = i * math.pi / 2
        for (inner, outer) in ((0.10, 0.17), (0.23, 0.74)):
            r = (inner + outer) * 0.5
            box(f"hair{i}_{inner}", (r * math.cos(a), r * math.sin(a), (z0 + z1) * 0.5),
                (outer - inner, 0.022, z1 - z0), "glow_green", 1, angle=a)
        for k in range(1, 6):
            r = 0.23 + 0.09 * k
            if abs(r - 0.6) < 0.04:
                continue
            box(f"tick{i}_{k}", (r * math.cos(a), r * math.sin(a), (z0 + z1) * 0.5),
                (0.014, 0.08 if k % 2 else 0.05, z1 - z0), "glow_green", 1, angle=a)
    disc("dot", 0.03, z0, z1, "glow_green", 1, segments=24)
    # the bug, raised dark over the glass, head up
    ellipsoid("abdomen", (0.0, -0.17, 0.05), (0.15, 0.24, 0.06), "bug", 1)
    ellipsoid("thorax", (0.0, 0.11, 0.06), (0.09, 0.10, 0.05), "bug", 1)
    ellipsoid("head", (0.0, 0.25, 0.055), (0.07, 0.06, 0.045), "bug", 1)
    legs = [
        [(0.07, 0.15), (0.22, 0.24), (0.30, 0.36)],
        [(0.08, 0.10), (0.26, 0.06), (0.40, 0.12)],
        [(0.07, 0.04), (0.22, -0.10), (0.30, -0.30)],
    ]
    for index, leg in enumerate(legs):
        for sign in (-1, 1):
            tube(f"leg{index}{sign}", [(sign * x, y) for x, y in leg], 0.018, "bug", 1, 0.05, 0.8)
    for sign in (-1, 1):
        tube(f"antenna{sign}", [(sign * 0.03, 0.29), (sign * 0.08, 0.40), (sign * 0.16, 0.46)],
             0.010, "bug", 1, 0.05, 0.8)


def star(gem):
    """The sixteen-point star: eight big faceted points (a gold border round a steel
    pyramid each), eight small gold rays between, a gold bezel and a glowing gem."""
    # flat gold star under everything, the border of the big points
    outline = []
    for i in range(16):
        a = math.pi / 2 + math.tau * i / 16
        r = 1.0 if i % 2 == 0 else 0.46
        outline.append((r * math.cos(a), r * math.sin(a)))
    polygon_solid("star_base", outline, -0.10, 0.03, "gold", 1, bevel=0.02, segments=2,
                  bevel_angle=30)
    # the big points' faceted steel pyramids, inset in their gold border
    for i in range(8):
        a = math.pi / 2 + math.tau * i / 8
        side = math.tau / 16
        tip = (0.88 * math.cos(a), 0.88 * math.sin(a))
        left = (0.42 * math.cos(a - side * 0.8), 0.42 * math.sin(a - side * 0.8))
        right = (0.42 * math.cos(a + side * 0.8), 0.42 * math.sin(a + side * 0.8))
        root = (0.30 * math.cos(a), 0.30 * math.sin(a))
        bm = bmesh.new()
        v_tip = bm.verts.new((tip[0], tip[1], 0.03))
        v_left = bm.verts.new((left[0], left[1], 0.03))
        v_right = bm.verts.new((right[0], right[1], 0.03))
        v_root = bm.verts.new((root[0], root[1], 0.03))
        ridge_far = bm.verts.new((tip[0] * 0.86, tip[1] * 0.86, 0.06))
        ridge_near = bm.verts.new((root[0] * 1.25, root[1] * 1.25, 0.13))
        bm.faces.new((v_left, ridge_far, v_tip))
        bm.faces.new((v_tip, ridge_far, v_right))
        bm.faces.new((v_left, ridge_near, ridge_far))
        bm.faces.new((ridge_far, ridge_near, v_right))
        bm.faces.new((v_root, ridge_near, v_left))
        bm.faces.new((v_right, ridge_near, v_root))
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        for face in bm.faces:
            if face.normal.z < 0:
                face.normal_flip()
        mesh = bpy.data.meshes.new(f"point{i}")
        bm.to_mesh(mesh)
        bm.free()
        new_object(f"point{i}", mesh, "star_steel", 1)
        # the point's gold ridge edges
        tube(f"edge_l{i}", [left, (tip[0] * 0.99, tip[1] * 0.99)], 0.018, "gold", 1, 0.045, 0.8)
        tube(f"edge_r{i}", [right, (tip[0] * 0.99, tip[1] * 0.99)], 0.018, "gold", 1, 0.045, 0.8)
    # small gold rays between the big points
    for i in range(8):
        a = math.pi / 2 + math.tau * (i + 0.5) / 8
        side = 0.07
        tip = (0.74 * math.cos(a), 0.74 * math.sin(a))
        b1 = (0.36 * math.cos(a - side), 0.36 * math.sin(a - side))
        b2 = (0.36 * math.cos(a + side), 0.36 * math.sin(a + side))
        bm = bmesh.new()
        v = [bm.verts.new((p[0], p[1], 0.03)) for p in (b1, tip, b2)]
        ridge = bm.verts.new((0.40 * math.cos(a), 0.40 * math.sin(a), 0.15))
        bm.faces.new((v[0], ridge, v[1]))
        bm.faces.new((v[1], ridge, v[2]))
        for face in bm.faces:
            face.normal_update()
            if face.normal.z < 0:
                face.normal_flip()
        mesh = bpy.data.meshes.new(f"ray{i}")
        bm.to_mesh(mesh)
        bm.free()
        new_object(f"ray{i}", mesh, "gold", 1)
    # the bezel and the gem
    torus("bezel", 0.33, 0.065, (0.0, 0.0, 0.14), "gold", 1, major_segments=64, minor_segments=16,
          squash=0.8)
    disc("bezel_seat", 0.34, 0.03, 0.12, "gold", 1, segments=64, bevel=0.01)
    ellipsoid("gem", (0.0, 0.0, 0.12), (0.29, 0.29, 0.14), gem, 1, segments=48, rings=24)


def supporter():
    star("gem_amber")


def videographer():
    star("gem_cyan")
    # a film camera in relief over the gem
    z = 0.25
    box("camera_body", (-0.03, -0.05, z), (0.24, 0.15, 0.05), "camera", 1, bevel=0.02)
    lens = [(0.09, -0.03), (0.19, -0.11), (0.19, 0.03 + 0.02), (0.09, -0.03 + 0.04)]
    lens = [(0.09, -0.09), (0.19, -0.13), (0.19, 0.03), (0.09, -0.01)]
    polygon_solid("camera_lens", lens, z - 0.022, z + 0.022, "camera", 1, bevel=0.008, segments=1)
    for x in (-0.10, 0.04):
        disc(f"reel{x}", 0.065, z - 0.02, z + 0.025, "camera", 1, centre=(x, 0.09), segments=32,
             bevel=0.01, bevel_segments=2)


MEDALS = {
    "early_tester": tester,
    "early_contributor": contributor,
    "bug_hunter": bug_hunter,
    "supporter": supporter,
    "videographer": videographer,
}

# ---------------------------------------------------------------------------
# Export.
# ---------------------------------------------------------------------------


def to_bytes(value):
    return max(0, min(255, int(round(value * 255))))


# Occlusion: rays over the hemisphere round each vertex's normal (a fixed spiral, so the
# output stays the same), how many get out within OCCLUSION_REACH.
OCCLUSION_RAYS = 32
OCCLUSION_REACH = 0.22


def hemisphere():
    rays = []
    golden = math.pi * (3 - math.sqrt(5))
    for i in range(OCCLUSION_RAYS):
        z = 1 - (i + 0.5) / OCCLUSION_RAYS  # cosine-ish: more rays towards the normal
        r = math.sqrt(max(0.0, 1 - z * z))
        a = golden * i
        rays.append(Vector((r * math.cos(a), r * math.sin(a), z)))
    return rays


def scene_tree(depsgraph):
    """Every surface of the scene in one BVH tree, to cast the occlusion's rays."""
    from mathutils.bvhtree import BVHTree

    points, triangles = [], []
    for obj in sorted(bpy.context.scene.objects, key=lambda o: o.name):
        if obj.type not in {"MESH", "CURVE"}:
            continue
        evaluated = obj.evaluated_get(depsgraph)
        mesh = evaluated.to_mesh()
        mesh.calc_loop_triangles()
        offset = len(points)
        points.extend(evaluated.matrix_world @ v.co for v in mesh.vertices)
        triangles.extend(tuple(offset + i for i in tri.vertices) for tri in mesh.loop_triangles)
        evaluated.to_mesh_clear()
    return BVHTree.FromPolygons(points, triangles)


def occlusion(tree, rays, co, n):
    """How open the surface at `co` facing `n` is, 0..1."""
    basis = n.to_track_quat("Z", "Y").to_matrix()
    start = co + n * 0.003
    free = 0.0
    total = 0.0
    for ray in rays:
        weight = ray.z
        total += weight
        hit = tree.ray_cast(start, basis @ ray, OCCLUSION_REACH)
        if hit[0] is None:
            free += weight
        else:
            free += weight * min(1.0, hit[3] / OCCLUSION_REACH) ** 2
    return free / total


def export(path):
    depsgraph = bpy.context.evaluated_depsgraph_get()
    tree = scene_tree(depsgraph)
    rays = hemisphere()
    vertices = []
    indices = []
    seen = {}
    for obj in sorted(bpy.context.scene.objects, key=lambda o: o.name):
        if obj.type not in {"MESH", "CURVE"}:
            continue
        part = int(obj.get("part", 1))
        evaluated = obj.evaluated_get(depsgraph)
        mesh = evaluated.to_mesh()
        mesh.set_sharp_from_angle(angle=math.radians(38))
        for polygon in mesh.polygons:
            polygon.use_smooth = True
        mesh.calc_loop_triangles()
        matrix = evaluated.matrix_world
        normal_matrix = matrix.to_3x3().inverted().transposed()
        uv_layer = mesh.uv_layers.get("uv")
        corner_normals = mesh.corner_normals
        materials = [m.name if m else "steel" for m in mesh.materials] or ["steel"]
        for tri in mesh.loop_triangles:
            name = materials[min(tri.material_index, len(materials) - 1)]
            colour, metallic, roughness, emission, kind = MATERIALS[name]
            for loop_index in tri.loops:
                loop = mesh.loops[loop_index]
                co = matrix @ mesh.vertices[loop.vertex_index].co
                n = (normal_matrix @ corner_normals[loop_index].vector).normalized()
                uv = uv_layer.data[loop_index].uv if uv_layer else (0.0, 0.0)
                key = (
                    round(co.x, 5), round(co.y, 5), round(co.z, 5),
                    int(round(n.x * 127)), int(round(n.y * 127)), int(round(n.z * 127)),
                    part, name, round(uv[0], 4), round(uv[1], 4),
                )
                index = seen.get(key)
                if index is None:
                    index = len(vertices)
                    seen[key] = index
                    # darker recesses; never black, the studio's room light still reaches
                    shade = 0.3 + 0.7 * occlusion(tree, rays, co, n)
                    vertices.append(
                        struct.pack(
                            "<3f3bB4B4B2e",
                            co.x, co.y, co.z,
                            key[3], key[4], key[5], part,
                            (colour >> 16) & 0xFF, (colour >> 8) & 0xFF, colour & 0xFF, to_bytes(shade),
                            to_bytes(metallic), to_bytes(roughness), to_bytes(emission), kind,
                            uv[0], uv[1],
                        )
                    )
                indices.append(index)
        evaluated.to_mesh_clear()
    if len(vertices) > 0xFFFF:
        raise SystemExit(f"{path}: {len(vertices)} vertices, past what u16 indices hold")
    with open(path, "wb") as out:
        out.write(b"SJKM")
        out.write(struct.pack("<3I", 1, len(vertices), len(indices)))
        for vertex in vertices:
            out.write(vertex)
        out.write(struct.pack(f"<{len(indices)}H", *indices))
    return len(vertices), len(indices) // 3


def main():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    if not argv:
        raise SystemExit("usage: blender -b --python build_medals.py -- <output folder> [ids]")
    out = argv[0]
    only = set(argv[1:])
    os.makedirs(out, exist_ok=True)
    for medal_id, build in MEDALS.items():
        if only and medal_id not in only:
            continue
        clear_scene()
        build()
        ribbon(medal_id)
        path = os.path.join(out, f"{medal_id}.medal")
        count, triangles = export(path)
        print(f"{medal_id}: {count} vertices, {triangles} triangles -> {path}")


if __name__ == "__main__":
    main()
