"""The Jedi cube's and the engram's models and pictures, designed here (10/12/2026).

Until then both were Sol's generated models (Tripo, 08/11/2026) decimated and baked in
Blender; Sol found them too lumpy ("it looks too AI gen"), so they are drawn here
instead, like the Sith pyramid's clean low poly: every face placed on purpose, the
detail (engraved lines, raised emblems, rounded bevels) written as height fields and
baked into each model's normal map, colour and glow pictures.

Writes, in `crates/sjk-viewer/assets/holocron/art/` (read by holocron_forms.py and
holocron_assets.py, which make the game's files from them):

- `jedi_cube/jedi_cube.obj` (one object, `low_body`) with `body.jpg`, `body_glow.jpg`
  and `body_n.png`: a steel cube with bevelled edges, a recessed green glass panel on
  each face behind a glowing channel, an engraved emblem on the glass, and a corner cap
  on each corner with a glowing jewel where its tip is cut off;
- `gold_engram/gold_engram.obj` (20 objects, `plate_00` .. `plate_19`) with the same
  three pictures: a gold gem of twenty triangular plates on an icosahedron stretched a
  little along its height, each plate a slab with bevelled rims and an engraved rune,
  apart from the next so the seams and the core glow between them. Every vertex of a
  plate keeps the plate's normal (holocron_forms.py gives it), so the plates' breathing
  (`deformVertexes wave`) moves each as one; the bevels' own slope lives in the normal
  map instead.

The models are in the game's units (z up, centred on the holocron); the pictures'
t counts down from the top, and the normal maps are tangent space with green along t
(down), as `material_map_models.rs` reads them: each texel is solved against the very
frame the stage program builds (the screen-derivative cotangent frame about the
vertex normal), so the slanted bevels of a plate, whose vertices carry the plate's
normal, still light as slanted faces.

Run from the repository root (Python 3 with numpy, scipy and Pillow), then remake the
game's files:

    python scripts/holocron_sculpts.py
    python scripts/holocron_assets.py tiers crates/sjk-viewer/assets/holocron
"""

import math
import sys
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage
from scipy.spatial import HalfspaceIntersection

ART = Path(__file__).resolve().parent.parent / "crates/sjk-viewer/assets/holocron/art"
ATLAS = 1024
JPEG_QUALITY = 92


def unit(v) -> np.ndarray:
    v = np.asarray(v, float)
    return v / np.linalg.norm(v)


def smoothstep(edge0, edge1, x):
    t = np.clip((x - edge0) / (edge1 - edge0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


# ---------------------------------------------------------------------------
# Charts, polygons and the bake.


@dataclass
class Chart:
    """A flat projection of some polygons into a rectangle of the atlas: a 3D point p
    lands at the local (x, y) = ((p - origin) . u, (p - origin) . v) units from the
    rectangle's centre (v points down the picture), `scale` pixels a unit. `paint(x, y)`
    gives the height (units, out of the surface), the colour and the glow (float RGB
    0..255) at local points; `centre` is the local point the rectangle is centred on; charts may be shared by many polygons painted alike."""

    rect: tuple
    scale: float
    paint: object
    # The local point at the rectangle's centre.
    centre: tuple = (0.0, 0.0)
    polygons: list = field(default_factory=list)


@dataclass
class Polygon:
    """A convex polygon, counter-clockwise seen from outside, with its chart's frame
    (origin, u, v) and the normal its vertices carry."""

    points: list
    chart: Chart
    origin: np.ndarray
    u: np.ndarray
    v: np.ndarray
    vertex_normal: np.ndarray

    @property
    def facet(self) -> np.ndarray:
        return _newell(self.points)

    def local(self, p) -> tuple:
        d = np.asarray(p, float) - self.origin
        return float(d @ self.u), float(d @ self.v)

    def uv(self, p) -> tuple:
        """The picture coordinate (s, t from the top) of a point of the polygon."""
        x, y = self.local(p)
        x0, y0, w, h = self.chart.rect
        cx, cy = self.chart.centre
        return ((x0 + w / 2 + (x - cx) * self.chart.scale) / ATLAS, (y0 + h / 2 + (y - cy) * self.chart.scale) / ATLAS)


def _newell(points) -> np.ndarray:
    n = np.zeros(3)
    for a, b in zip(points, points[1:] + points[:1]):
        n += np.cross(a, b)
    return unit(n)


class Model:
    """Polygons in named objects, each in a chart."""

    def __init__(self):
        self.objects: dict[str, list[Polygon]] = {}

    def add(self, obj: str, points, chart: Chart, origin, u, v, facing, vertex_normal=None) -> Polygon:
        """A polygon, its corners turned counter-clockwise seen from the `facing`
        side."""
        points = [np.asarray(p, float) for p in points]
        if _newell(points) @ np.asarray(facing, float) < 0:
            points = points[::-1]
        polygon = Polygon(points, chart, np.asarray(origin, float), unit(u), unit(v), None)
        polygon.vertex_normal = polygon.facet if vertex_normal is None else unit(vertex_normal)
        self.objects.setdefault(obj, []).append(polygon)
        chart.polygons.append(polygon)
        return polygon

    def triangles(self) -> int:
        return sum(len(p.points) - 2 for polygons in self.objects.values() for p in polygons)

    def write_obj(self, path: Path, note: str) -> None:
        """A triangulated OBJ (counter-clockwise outside, the picture's t up as OBJ has
        it), the vertices' normals the polygons' vertex normals."""
        lines = [f"# {note}", "# Made by scripts/holocron_sculpts.py: edit that, not this."]
        v = vt = vn = 0
        for name, polygons in self.objects.items():
            lines.append(f"o {name}")
            for polygon in polygons:
                n = polygon.vertex_normal
                lines.append(f"vn {n[0]:.6f} {n[1]:.6f} {n[2]:.6f}")
                vn += 1
                first_v, first_vt = v + 1, vt + 1
                for p in polygon.points:
                    s, t = polygon.uv(p)
                    lines.append(f"v {p[0]:.6f} {p[1]:.6f} {p[2]:.6f}")
                    lines.append(f"vt {s:.6f} {1.0 - t:.6f}")
                    v += 1
                    vt += 1
                for i in range(1, len(polygon.points) - 1):
                    corners = (0, i, i + 1)
                    lines.append("f " + " ".join(f"{first_v + c}/{first_vt + c}/{vn}" for c in corners))
        path.write_text("\n".join(lines) + "\n", encoding="ascii", newline="\n")


def shader_frame(polygon: Polygon):
    """The tangent, bitangent and normal the stage program builds on this polygon
    (`model_normal_prepare`): the screen-derivative cotangent frame about the vertex
    normal, its axes along the picture's s and t (down)."""
    n = polygon.vertex_normal
    f = polygon.facet
    # The polygon's plane lifted from the chart's: dp/dx and dp/dy of the local point.
    w = np.cross(polygon.u, polygon.v)
    lift_u = polygon.u - (f @ polygon.u) / (f @ w) * w
    lift_v = polygon.v - (f @ polygon.v) / (f @ w) * w
    det = np.sign(np.cross(lift_u, lift_v) @ n)
    tangent = unit(-det * np.cross(n, lift_v))
    bitangent = unit(det * np.cross(n, lift_u))
    return tangent, bitangent, n, lift_u, lift_v


def bake(model: Model, charts: list[Chart]):
    """The atlas's colour, glow and normal pictures (float 0..255, the normal map's
    rgb 0..1)."""
    colour = np.zeros((ATLAS, ATLAS, 3))
    glow = np.zeros((ATLAS, ATLAS, 3))
    normal = np.zeros((ATLAS, ATLAS, 3))
    filled = np.zeros((ATLAS, ATLAS), bool)
    for chart in charts:
        x0, y0, w, h = chart.rect
        ys, xs = np.mgrid[y0 : y0 + h, x0 : x0 + w] + 0.5
        lx = (xs - (x0 + w / 2)) / chart.scale + chart.centre[0]
        ly = (ys - (y0 + h / 2)) / chart.scale + chart.centre[1]
        height, rgb, lit = chart.paint(lx, ly)
        gy, gx = np.gradient(height, 1.0 / chart.scale)
        # Which polygon each texel belongs to (the nearest, past their edges).
        owner = np.full((h, w), -1)
        for index, polygon in enumerate(chart.polygons):
            pts = [polygon.local(p) for p in polygon.points]
            inside = np.ones((h, w), bool)
            for (ax, ay), (bx, by) in zip(pts, pts[1:] + pts[:1]):
                # The projection keeps the polygon's winding when it faces the chart.
                side = (bx - ax) * (ly - ay) - (by - ay) * (lx - ax)
                inside &= side >= -1e-9 if _faces_chart(polygon) else side <= 1e-9
            owner[inside & (owner < 0)] = index
        if (owner < 0).all():
            continue
        _, (iy, ix) = ndimage.distance_transform_edt(owner < 0, return_indices=True)
        owner = owner[iy, ix]
        n_out = np.zeros((h, w, 3))
        for index, polygon in enumerate(chart.polygons):
            mask = owner == index
            if not mask.any():
                continue
            tangent, bitangent, n, lift_u, lift_v = shader_frame(polygon)
            f = polygon.facet
            # The surface's gradient of the height, on the polygon's plane.
            g = np.stack([gx[mask], gy[mask]], -1)
            metric = np.array(((lift_u @ lift_u, lift_u @ lift_v), (lift_v @ lift_u, lift_v @ lift_v)))
            coeffs = g @ np.linalg.inv(metric).T
            grad = coeffs[:, :1] * lift_u + coeffs[:, 1:] * lift_v
            detail = f - grad
            detail /= np.linalg.norm(detail, axis=1, keepdims=True)
            frame = np.stack([tangent, bitangent, n], 1)
            solved = detail @ np.linalg.inv(frame).T
            solved[:, 2] = np.maximum(solved[:, 2], 0.05)
            solved *= 0.5 / np.linalg.norm(solved, axis=1, keepdims=True)
            n_out[mask] = 0.5 + solved
        region = (slice(y0, y0 + h), slice(x0, x0 + w))
        colour[region] = rgb
        glow[region] = lit
        normal[region] = n_out
        filled[region] = True
    # The atlas's unused corners: the nearest chart's texels.
    _, (iy, ix) = ndimage.distance_transform_edt(~filled, return_indices=True)
    return colour[iy, ix], glow[iy, ix], normal[iy, ix]


def _faces_chart(polygon: Polygon) -> bool:
    """Whether the polygon, seen from outside, keeps the chart's orientation (it then
    winds clockwise in the picture, whose v points down)."""
    return polygon.facet @ np.cross(polygon.u, polygon.v) > 0


def save(folder: Path, model: Model, charts: list[Chart], note: str) -> None:
    folder.mkdir(parents=True, exist_ok=True)
    model.write_obj(folder / f"{folder.name}.obj", note)
    colour, glow, normal = bake(model, charts)
    Image.fromarray(colour.round().clip(0, 255).astype(np.uint8)).save(folder / "body.jpg", quality=JPEG_QUALITY)
    Image.fromarray(glow.round().clip(0, 255).astype(np.uint8)).save(folder / "body_glow.jpg", quality=JPEG_QUALITY)
    Image.fromarray((normal * 255).round().clip(0, 255).astype(np.uint8)).save(folder / "body_n.png", optimize=True)
    print(f"{folder.name}: {model.triangles()} triangles in {len(model.objects)} object(s)")


# ---------------------------------------------------------------------------
# Painting helpers: distances (negative inside) and engraving profiles.


def box_distance(x, y, half_x, half_y, round_by=0.0):
    qx = np.abs(x) - half_x + round_by
    qy = np.abs(y) - half_y + round_by
    outside = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0))
    return outside + np.minimum(np.maximum(qx, qy), 0) - round_by


def segment_distance(x, y, a, b):
    ax, ay = a
    bx, by = b
    dx, dy = bx - ax, by - ay
    t = np.clip(((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy), 0, 1)
    return np.hypot(x - ax - t * dx, y - ay - t * dy)


def polygon_distance(x, y, corners):
    """Signed distance to a convex polygon given counter-clockwise in (x, y) (negative
    inside)."""
    d = np.full(np.shape(x), np.inf)
    inside = np.ones(np.shape(x), bool)
    for a, b in zip(corners, corners[1:] + corners[:1]):
        d = np.minimum(d, segment_distance(x, y, a, b))
        inside &= (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]) >= 0
    return np.where(inside, -d, d)


def groove(distance, width, depth):
    """A V-cut groove along the zero line of `distance`: its depth below the surface."""
    return -depth * (1.0 - smoothstep(0.0, width / 2, np.abs(distance)))


def raised(distance, height, soft):
    """A plateau `height` high inside `distance` < 0, its edge sloped over `soft`."""
    return height * (1.0 - smoothstep(-soft, soft, distance))


def line_mask(distance, width):
    return 1.0 - smoothstep(width * 0.3, width * 0.5 + 0.004, np.abs(distance))


def noise(shape, seed, blur):
    rng = np.random.default_rng(seed)
    return ndimage.gaussian_filter(rng.standard_normal(shape), blur, mode="wrap")


def brushed(shape, seed, along_x=True):
    """Fine streaks of brushed metal, -1..1-ish."""
    rng = np.random.default_rng(seed)
    field = rng.standard_normal(shape)
    sigma = (0.4, 18.0) if along_x else (18.0, 0.4)
    streaks = ndimage.gaussian_filter(field, sigma, mode="wrap")
    return streaks / (streaks.std() + 1e-9)


def mix(a, b, t):
    t = np.asarray(t)[..., None]
    return np.asarray(a, float) * (1 - t) + np.asarray(b, float) * t


def tint(shape, rgb):
    return np.broadcast_to(np.asarray(rgb, float), (*shape, 3)).copy()


# ---------------------------------------------------------------------------
# Convex solids from half-spaces (the corner caps).


def convex_solid(planes, inside):
    """The faces of the convex solid inside every plane (normal, offset: n . p <=
    offset): each plane's polygon, counter-clockwise seen from outside, with its
    normal; planes that cut nothing are dropped."""
    halfspaces = np.array([[*n, -d] for n, d in planes], float)
    points = HalfspaceIntersection(halfspaces, np.asarray(inside, float)).intersections
    points = np.unique(np.round(points, 6), axis=0)
    faces = []
    for n, d in planes:
        n = np.asarray(n, float)
        on = points[np.abs(points @ n - d) < 1e-5]
        if len(on) < 3:
            continue
        centre = on.mean(0)
        a = unit(on[0] - centre)
        b = np.cross(n, a)
        order = np.argsort([math.atan2((p - centre) @ b, (p - centre) @ a) for p in on])
        faces.append((n, [on[i] for i in order]))
    return faces


# ---------------------------------------------------------------------------
# The Jedi cube.

CUBE_HALF = 2.75  # the body's half edge
CUBE_CHAMFER = 0.16  # its edges' bevel, on each face
CHANNEL_OUT = 1.80  # the glowing channel round the panel: its outer edge
CHANNEL_IN = 1.64  # its inner edge (the panel's foot)
CHANNEL_DEPTH = 0.18
PANEL_DROP = 0.07  # the glass panel's top under the frame
PANEL_BEVEL = 0.10
CAP_SIZE = 0.85  # each corner cap: how far it reaches in along the faces
CAP_RISE = 0.14  # how far it stands out of them
CAP_CHAMFER = 0.06
CAP_CUT = 0.50  # its tip cut off into a jewel, along each edge

STEEL = (150, 156, 162)
STEEL_DARK = (92, 98, 104)
GLASS = (18, 64, 50)
GREEN_GLOW = (84, 255, 168)
GREEN_SOFT = (30, 120, 80)


def cube_face_paint(top: bool):
    """A face of the cube: the steel frame (an engraved line between the caps), the
    glowing channel, the glass panel with its emblem."""
    a = CUBE_HALF

    def paint(x, y):
        shape = x.shape
        ring = np.maximum(np.abs(x), np.abs(y))
        r = np.hypot(x, y)
        frame = ring >= CHANNEL_OUT
        channel = (ring < CHANNEL_OUT) & (ring >= CHANNEL_IN)
        panel = ring < CHANNEL_IN
        height = np.zeros(shape)
        # The frame: an engraved line halfway out, stopping short of the caps, and a
        # notch at each side's middle.
        mid = (CHANNEL_OUT + a - CUBE_CHAMFER) / 2
        along = np.minimum(np.abs(x), np.abs(y))
        line_d = np.where(along < a - CAP_SIZE - 0.12, np.abs(ring - mid), 1.0)
        notch_d = np.maximum(np.abs(along) - 0.18, np.abs(ring - mid))
        frame_cut = groove(np.minimum(line_d, notch_d), 0.06, 0.025) + groove(box_distance(along, ring - mid, 0.18, 0.09), 0.05, 0.02)
        height += np.where(frame, frame_cut, 0)
        # The panel: the emblem raised and engraved on the glass.
        emblem_h, emblem_lit, emblem_metal = (top_emblem if top else side_emblem)(x, y)
        height += np.where(panel, emblem_h, 0)
        # Rounded rims where the frame drops into the channel and at the panel's bevel.
        height += np.where(frame, -0.03 * (1 - smoothstep(0.0, 0.05, ring - CHANNEL_OUT)), 0)
        grain = brushed(shape, 3, along_x=True)
        steel = tint(shape, STEEL) * (1 + 0.05 * grain[..., None])
        steel *= (1 - 0.55 * smoothstep(0.0, -0.025, frame_cut))[..., None]
        glass_rgb = mix(GLASS, (34, 110, 84), smoothstep(1.6, 0.2, r))
        glass_rgb *= (1 + 0.06 * noise(shape, 5, 6.0))[..., None]
        glass_rgb = mix(glass_rgb, tint(shape, (190, 200, 205)), emblem_metal)
        rgb = np.where(frame[..., None], steel, glass_rgb)
        rgb = np.where(channel[..., None], tint(shape, (60, 200, 140)), rgb)
        lit = np.zeros((*shape, 3))
        lit += channel[..., None] * np.asarray(GREEN_GLOW, float)
        # The glass glows softly from within, the emblem's lines brightly.
        inner = smoothstep(1.7, 0.0, r) * 0.55
        lit += (panel * inner)[..., None] * np.asarray(GREEN_SOFT, float)
        lit += (panel * emblem_lit)[..., None] * np.asarray(GREEN_GLOW, float)
        lit *= (1 - emblem_metal)[..., None]
        return height, rgb, lit

    return paint


def side_emblem(x, y):
    """The side faces' emblem: a ring with eight ticks, and a tall four-pointed star
    (a blade upright, a short bar across) raised in steel at its middle."""
    r = np.hypot(x, y)
    ring_d = np.abs(r - 1.12)
    angle = np.arctan2(y, x)
    tick = np.abs(((angle / (math.tau / 8)) + 0.5) % 1.0 - 0.5) * (math.tau / 8) * r
    tick_d = np.maximum(tick, np.abs(r - 1.34) - 0.1)
    star = np.maximum(np.abs(x) / 0.2 + np.abs(y) / 0.98, 0)
    bar = np.abs(x) / 0.62 + np.abs(y) / 0.16
    star_d = (np.minimum(star, bar) - 1.0) * 0.18
    height = groove(ring_d, 0.07, 0.04) + groove(tick_d, 0.05, 0.03) + raised(star_d, 0.05, 0.02)
    height += groove(star_d - 0.06, 0.04, 0.03) * (star_d > -0.04)
    lit = line_mask(ring_d, 0.07) + line_mask(tick_d, 0.05) + line_mask(star_d - 0.06, 0.04) * 0.9
    metal = 1.0 - smoothstep(-0.015, 0.0, star_d)
    return height, np.clip(lit, 0, 1), metal


def top_emblem(x, y):
    """The top and bottom faces' emblem: two rings and a hexagon raised in steel
    between them, a dot at its heart."""
    r = np.hypot(x, y)
    angle = np.arctan2(y, x)
    hexagon = r * np.cos(((angle + math.pi / 6) % (math.pi / 3)) - math.pi / 6)
    hex_d = hexagon - 0.62
    inner_ring = np.abs(r - 0.92)
    outer_ring = np.abs(r - 1.28)
    dot_d = r - 0.16
    height = groove(inner_ring, 0.06, 0.035) + groove(outer_ring, 0.07, 0.04) + raised(hex_d, 0.05, 0.02)
    height += groove(hex_d - 0.06, 0.04, 0.03) + groove(dot_d, 0.05, 0.03)
    lit = line_mask(inner_ring, 0.06) + line_mask(outer_ring, 0.07) + line_mask(hex_d - 0.06, 0.04) + (dot_d < 0)
    metal = (1.0 - smoothstep(-0.015, 0.0, hex_d)) * smoothstep(-0.01, 0.01, dot_d)
    return height, np.clip(lit, 0, 1), metal


def wall_paint(x, y):
    """The channel's walls: lit green, a little brighter toward the floor."""
    shape = x.shape
    lit = tint(shape, GREEN_GLOW) * 0.85
    return np.zeros(shape), tint(shape, (60, 200, 140)), lit


def strip_paint(colour, half_width, edge_slope):
    """A bevel strip (u along it, v across, centred): brushed steel, its long edges
    rounded off in the normal map (sloping `edge_slope` at them)."""

    def paint(x, y):
        shape = x.shape
        height = -edge_slope * np.minimum(y * y, half_width * half_width) / (2 * half_width)
        rgb = tint(shape, colour) * (1 + 0.05 * brushed(shape, 7)[..., None])
        rgb *= (1 + 0.12 * smoothstep(half_width, 0.0, np.abs(y)))[..., None]
        return height, rgb, np.zeros((*shape, 3))

    return paint


def cap_face_paint(x, y):
    """A corner cap's face: darker steel, an engraved ring round a small boss."""
    shape = x.shape
    r = np.hypot(x, y)
    ring = np.abs(r - 0.22)
    height = groove(ring, 0.05, 0.03) + raised(r - 0.1, 0.03, 0.02)
    grain = brushed(shape, 11, along_x=False)
    rgb = tint(shape, STEEL_DARK) * (1 + 0.06 * grain[..., None])
    rgb *= (1 - 0.5 * line_mask(ring, 0.05))[..., None]
    return height, rgb, np.zeros((*shape, 3))


def jewel_paint(x, y):
    """A cap's cut-off tip: a green jewel, domed, glowing brightest in its middle."""
    shape = x.shape
    r = np.hypot(x, y)
    height = 0.08 * np.sqrt(np.clip(1 - (r / 0.34) ** 2, 0, 1))
    heat = smoothstep(0.34, 0.0, r)
    rgb = mix((40, 150, 100), (200, 255, 225), heat)
    lit = mix((40, 190, 120), (210, 255, 230), heat)
    return height, rgb, lit


def axis_frame(n):
    """A face's picture axes: up the world's z (x for a face up or down)."""
    n = unit(n)
    up = np.array((0.0, 0.0, 1.0)) if abs(n[2]) < 0.9 else np.array((1.0, 0.0, 0.0))
    right = unit(np.cross(up, n))
    return right, -np.cross(n, right)


def jedi_cube() -> tuple[Model, list]:
    a, c = CUBE_HALF, CUBE_CHAMFER
    scale = 104.0
    cap_half = (CAP_SIZE + CAP_RISE) / 2
    side = Chart((0, 0, 576, 576), scale, cube_face_paint(False))
    top = Chart((576, 0, 448, 448), 448 / (2 * (a - c) + 0.3), cube_face_paint(True))
    strip = Chart((0, 576, 576, 48), scale, strip_paint(STEEL, c / math.sqrt(2), 0.5))
    walls = Chart((640, 960, 384, 40), scale, wall_paint)
    cap_strip = Chart((0, 672, 576, 32), 160, strip_paint(STEEL_DARK, CAP_CHAMFER / math.sqrt(2), 0.6))
    cap_face = Chart((576, 448, 192, 192), 160, cap_face_paint)
    jewel = Chart((768, 448, 192, 192), 200, jewel_paint)
    charts = [side, top, strip, walls, cap_strip, cap_face, jewel]
    model = Model()

    def put(points, chart, origin, u, v, facing):
        model.add("low_body", points, chart, origin, u, v, facing)

    # The body's six faces, each in relief: the frame, the channel (its walls lit),
    # the glass panel's bevel and top.
    for axis in range(3):
        for sign in (1, -1):
            n = np.zeros(3)
            n[axis] = sign
            right, down = axis_frame(n)
            centre = n * a
            chart = top if axis == 2 else side

            def square(h, depth=0.0, right=right, down=down, centre=centre, n=n):
                return [centre + right * x + down * y - n * depth for x, y in ((-h, -h), (h, -h), (h, h), (-h, h))]

            outer = square(a - c)
            rim = square(CHANNEL_OUT)
            floor_out = square(CHANNEL_OUT, CHANNEL_DEPTH)
            floor_in = square(CHANNEL_IN, CHANNEL_DEPTH)
            foot = square(CHANNEL_IN, PANEL_DROP + PANEL_BEVEL * 0.6)
            glass = square(CHANNEL_IN - PANEL_BEVEL, PANEL_DROP)
            for k in range(4):
                j = (k + 1) % 4
                outward = unit((rim[k] + rim[j]) / 2 - centre)
                for p, q in ((outer, rim), (floor_out, floor_in), (foot, glass)):
                    put([p[k], p[j], q[j], q[k]], chart, centre, right, down, n)
                for p, q, facing in ((rim, floor_out, -outward), (floor_in, foot, outward)):
                    quad = [p[k], p[j], q[j], q[k]]
                    put(quad, walls, sum(quad) / 4, unit(p[j] - p[k]), -n, facing)
            put(glass, chart, centre, right, down, n)
    # The body's bevelled edges (their ends run into the caps).
    for axis in range(3):
        i, j = (axis + 1) % 3, (axis + 2) % 3
        for si in (1, -1):
            for sj in (1, -1):
                e_i, e_j, e_k = np.eye(3)[i] * si, np.eye(3)[j] * sj, np.eye(3)[axis]
                length = a - c
                p1 = e_i * a + e_j * (a - c)
                p2 = e_i * (a - c) + e_j * a
                quad = [p1 - e_k * length, p1 + e_k * length, p2 + e_k * length, p2 - e_k * length]
                normal = unit(e_i + e_j)
                put(quad, strip, (p1 + p2) / 2, e_k, unit(p2 - p1), normal)
    # The corner caps: a small bevelled box on each corner, its tip cut off into a
    # jewel.
    for sx in (1, -1):
        for sy in (1, -1):
            for sz in (1, -1):
                s = np.array((sx, sy, sz), float)
                centre = s * (a - CAP_SIZE + cap_half)
                planes = []
                for axis in range(3):
                    for sign in (1, -1):
                        n = np.zeros(3)
                        n[axis] = sign
                        planes.append((n, n @ centre + cap_half))
                for axis in range(3):
                    i, j = (axis + 1) % 3, (axis + 2) % 3
                    for si in (1, -1):
                        for sj in (1, -1):
                            n = np.zeros(3)
                            n[i], n[j] = si, sj
                            n = unit(n)
                            planes.append((n, n @ centre + (2 * cap_half - CAP_CHAMFER) / math.sqrt(2)))
                tip = unit(s)
                planes.append((tip, tip @ centre + (3 * cap_half - CAP_CUT) / math.sqrt(3)))
                for n, points in convex_solid(planes, centre):
                    axes = int(np.sum(np.abs(n) > 1e-6))
                    if axes == 1:
                        right, down = axis_frame(n)
                        put(points, cap_face, centre + n * cap_half, right, down, n)
                    elif axes == 2:
                        along = (np.abs(n) < 1e-6).astype(float)
                        mid = centre + n * (2 * cap_half - CAP_CHAMFER) / math.sqrt(2)
                        put(points, cap_strip, mid, along, unit(np.cross(n, along)), n)
                    else:
                        right, down = axis_frame(n)
                        put(points, jewel, sum(points) / len(points), right, down, n)
    return model, charts


# ---------------------------------------------------------------------------
# The engram.

ENGRAM_RADIUS = 3.4  # the icosahedron's circumradius
ENGRAM_STRETCH = 1.2  # along z
PLATE_GAP = 0.10  # each plate's base drawn in from the icosahedron's face
PLATE_BEVEL = 0.26  # the rim's width
PLATE_RISE = 0.16  # its top over the base

GOLD = (142, 98, 32)
GOLD_BRIGHT = (204, 152, 64)
GOLD_DEEP = (58, 32, 8)
GOLD_GLOW = (255, 214, 130)


def icosahedron_faces():
    """The icosahedron's twenty faces, a corner straight up, stretched along z, each
    counter-clockwise from outside."""
    top = np.array((0.0, 0.0, 1.0))
    ring_z = 1 / math.sqrt(5)
    ring_r = 2 / math.sqrt(5)
    upper = [np.array((ring_r * math.cos(k * math.tau / 5), ring_r * math.sin(k * math.tau / 5), ring_z)) for k in range(5)]
    lower = [np.array((ring_r * math.cos((k + 0.5) * math.tau / 5), ring_r * math.sin((k + 0.5) * math.tau / 5), -ring_z)) for k in range(5)]
    bottom = -top
    faces = []
    for k in range(5):
        j = (k + 1) % 5
        faces.append(("cap_top", (top, upper[k], upper[j])))
        faces.append(("band_down", (upper[j], upper[k], lower[k])))
        faces.append(("band_up", (lower[k], lower[j], upper[j])))
        faces.append(("cap_bottom", (bottom, lower[j], lower[k])))
    stretch = np.array((ENGRAM_RADIUS, ENGRAM_RADIUS, ENGRAM_RADIUS * ENGRAM_STRETCH))
    out = []
    for kind, corners in faces:
        corners = [c * stretch for c in corners]
        n = np.cross(corners[1] - corners[0], corners[2] - corners[0])
        if n @ sum(corners) < 0:
            corners = corners[::-1]
        out.append((kind, corners))
    return out


def incircle(corners):
    a, b, c = corners
    la, lb, lc = np.linalg.norm(b - c), np.linalg.norm(c - a), np.linalg.norm(a - b)
    centre = (la * a + lb * b + lc * c) / (la + lb + lc)
    n = unit(np.cross(b - a, c - a))
    radius = abs(np.cross(unit(b - a), centre - a) @ n)
    return centre, radius


def apex(kind, corners):
    """The plate's odd corner (the one whose height the others do not share): the top
    of its picture."""
    z = [round(c[2], 4) for c in corners]
    for i in range(3):
        if z.count(z[i]) == 1:
            return i
    return 0


def plate_paint(top_tri, base_tri):
    """A plate in its own frame (2D corners, counter-clockwise in the picture's x right,
    y down mirrored): satin gold engraved with an inset line and a rune on the top,
    polished rims."""
    top_c = [tuple(p) for p in top_tri]
    centre = np.mean(top_tri, 0)
    inner = [tuple(centre + (p - centre) * 0.66) for p in top_tri]

    def paint(x, y):
        shape = x.shape
        top_d = polygon_distance(x, y, top_c)
        on_top = top_d < 0
        inset_d = polygon_distance(x, y, inner)
        r = np.hypot(x - centre[0], y - centre[1])
        angle = np.arctan2(y - centre[1], x - centre[0])
        hexagon = r * np.cos(((angle + math.pi / 6) % (math.pi / 3)) - math.pi / 6)
        nut_d = hexagon - 0.16
        spokes = np.min([segment_distance(x, y, tuple(centre + (np.array(p) - centre) * 0.3), p) for p in inner], 0)
        height = groove(inset_d, 0.07, 0.04) + groove(spokes, 0.05, 0.03)
        height += raised(nut_d, 0.05, 0.02) + groove(nut_d - 0.05, 0.04, 0.03)
        height = np.where(on_top, height, 0.0)
        # The top's edge rounded into the rim.
        rounding = -0.04 * (1 - smoothstep(-0.07, 0.0, top_d)) * on_top
        height += rounding
        cut = smoothstep(0.0, -0.03, height - rounding)
        satin = tint(shape, GOLD) * (1 + 0.045 * brushed(shape, 13)[..., None] + 0.04 * noise(shape, 17, 9.0)[..., None])
        polished = mix(GOLD_BRIGHT, GOLD, smoothstep(0.0, 0.3, top_d))
        rgb = np.where(on_top[..., None], satin, polished)
        rgb = mix(rgb, GOLD_DEEP, cut * 0.8)
        lit = (line_mask(inset_d, 0.07) + 0.8 * line_mask(spokes, 0.05) + line_mask(nut_d - 0.05, 0.04)) * on_top
        lit = np.clip(lit, 0, 1)
        return height, rgb, lit[..., None] * np.asarray(GOLD_GLOW, float)

    return paint


def gold_engram() -> tuple[Model, list]:
    faces = icosahedron_faces()
    model = Model()
    charts = {}
    slots = {"cap_top": (0, 0), "band_down": (512, 0), "band_up": (0, 512), "cap_bottom": (512, 512)}
    for index, (kind, corners) in enumerate(faces):
        centre, radius = incircle(corners)
        n = unit(np.cross(corners[1] - corners[0], corners[2] - corners[0]))
        base = [centre + (p - centre) * (radius - PLATE_GAP / 2) / radius for p in corners]
        top = [centre + (p - centre) * (radius - PLATE_GAP / 2 - PLATE_BEVEL) / radius + n * PLATE_RISE for p in corners]
        tip = apex(kind, corners)
        up = unit((corners[tip] - centre) - ((corners[tip] - centre) @ n) * n)
        right = unit(np.cross(up, n))
        down = -up
        if kind not in charts:
            local = lambda p: (float((p - centre) @ right), float((p - centre) @ down))  # noqa: E731
            top2 = [np.array(local(p)) for p in top]
            base2 = [np.array(local(p)) for p in base]
            lo, hi = np.min(base2, 0), np.max(base2, 0)
            reach = (hi - lo).max() / 2 + 0.1
            # Counter-clockwise in (x right, y down) is clockwise on screen: the
            # outside's winding, mirrored by the picture's y.
            if (top2[1][0] - top2[0][0]) * (top2[2][1] - top2[0][1]) - (top2[1][1] - top2[0][1]) * (top2[2][0] - top2[0][0]) < 0:
                top2, base2 = top2[::-1], base2[::-1]
            middle = tuple((lo + hi) / 2)
            charts[kind] = Chart((*slots[kind], 512, 512), 512 / (2 * reach), plate_paint(top2, base2), middle)
        chart = charts[kind]
        name = f"plate_{index:02d}"
        model.add(name, top, chart, centre, right, down, n, vertex_normal=n)
        for k in range(3):
            j = (k + 1) % 3
            quad = [base[k], base[j], top[j], top[k]]
            facing = n + unit(sum(quad) / 4 - centre - (sum(quad) / 4 - centre) @ n * n)
            model.add(name, quad, chart, centre, right, down, facing, vertex_normal=n)
    return model, list(charts.values())


def main() -> None:
    which = sys.argv[1:] or ["cube", "engram"]
    if "cube" in which:
        model, charts = jedi_cube()
        save(ART / "jedi_cube", model, charts, "The Jedi cube (SJK holocron, uncommon): z up, game units.")
    if "engram" in which:
        model, charts = gold_engram()
        save(ART / "gold_engram", model, charts, "The engram (SJK holocron, mythical): one object per plate, z up, game units.")


if __name__ == "__main__":
    main()
