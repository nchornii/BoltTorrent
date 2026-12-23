"""The icon of a .torrent file: a dark sheet that a lightning has split, and the lightning lights it. Modelled and rendered in
Blender, without its window:

    blender -b --factory-startup -P tools/brand/torrent_file.py -- out.png [size=1024] [samples=256] [view=turned|straight] [...]

`view=straight` is for the small sizes: there a turned sheet runs together. `make.py` packs what is rendered into the icon.
"""
import math
import sys
from pathlib import Path

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bolt  # noqa: E402

argv = sys.argv[sys.argv.index("--") + 1:]
OUT = str(Path(argv[0]).resolve())
OPT = dict(size="1024", samples="256", view="turned", dark="#202024", rough=".46", flap="#46464A", rise=".30", seen=".95", halo="23", high=".55", deep=".34", sheen="460")
OPT.update(a.split("=", 1) for a in argv[1:])


# ---- shapes: the field is 100 x 100 as in the logo, ten of it are one unit here ------------------------

def lin(h):
    return tuple((c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4) for c in (int(h[i:i + 2], 16) / 255 for i in (1, 3, 5))) + (1,)


def P(p):
    return ((p[0] - 50) / 10, (50 - p[1]) / 10)


def ring(shape, steps=16):
    return [P(p) for p in bolt.flat(shape, steps)]


def solid(name, me, mat, z=0.0, angle=32):
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    ob.location.z = z
    for f in me.polygons:
        f.use_smooth = True
    me.set_sharp_from_angle(angle=math.radians(angle))
    me.materials.clear()
    me.materials.append(mat)
    ob.parent = ROOT
    return ob


def slab(name, outline, depth, bevel, z, mat, res=8):
    """A plate with a rounded edge, its middle at z."""
    cu = bpy.data.curves.new(name, "CURVE")
    cu.dimensions, cu.fill_mode = "2D", "BOTH"
    cu.extrude, cu.bevel_depth, cu.bevel_resolution, cu.offset = max(0, depth / 2 - bevel), bevel, res, -bevel
    sp = cu.splines.new("POLY")
    sp.points.add(len(outline) - 1)
    for q, (x, y) in zip(sp.points, outline):
        q.co = (x, y, 0, 1)
    sp.use_cyclic_u = True
    ob = bpy.data.objects.new(name, cu)
    bpy.context.collection.objects.link(ob)
    bpy.context.view_layer.update()
    me = bpy.data.meshes.new_from_object(ob.evaluated_get(bpy.context.evaluated_depsgraph_get()))
    bpy.data.objects.remove(ob)
    bm = bmesh.new()
    bm.from_mesh(me)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(me)
    bm.free()
    return solid(name, me, mat, z)


def leaf(name, outline, depth, bevel, height, mat, rings=28):
    """A thin curved plate: a rounded outline without hollows, its height given by `height(x, y)`."""
    n = len(outline)
    cx, cy = sum(x for x, _ in outline) / n, sum(y for _, y in outline) / n
    reach = min(math.hypot(x - cx, y - cy) for x, y in outline)
    rows = [(k / rings * (1 - bevel / reach), depth / 2) for k in range(1, rings + 1)]
    rows += [(1 - bevel / reach * (1 - math.sin(a)), depth / 2 - bevel * (1 - math.cos(a))) for a in (math.pi / 2 * i / 8 for i in range(1, 9))]
    rows += [(s, -z) for s, z in reversed(rows)]
    vs, fs = [], []
    for s, z in rows:
        for x, y in outline:
            px, py = cx + (x - cx) * s, cy + (y - cy) * s
            vs.append((px, py, height(px, py) + z))
    for k in range(len(rows) - 1):
        fs += [(k * n + i, k * n + (i + 1) % n, (k + 1) * n + (i + 1) % n, (k + 1) * n + i) for i in range(n)]
    for top, base in ((depth / 2, 0), (-depth / 2, (len(rows) - 1) * n)):
        vs.append((cx, cy, height(cx, cy) + top))
        fs += [(len(vs) - 1, base + i, base + (i + 1) % n) for i in range(n)]
    me = bpy.data.meshes.new(name)
    me.from_pydata(vs, [], fs)
    bm = bmesh.new()
    bm.from_mesh(me)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(me)
    bm.free()
    return solid(name, me, mat, 0, 50)


# ---- matter and light ------------------------------------------------------------------------------------

def matter(name, color, **kw):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = shader(m)
    b.inputs["Base Color"].default_value = color
    for k, v in kw.items():
        b.inputs[{"rough": "Roughness", "metal": "Metallic", "ior": "IOR", "clear": "Transmission Weight", "coat": "Coat Weight", "coat_rough": "Coat Roughness",
                  "sub": "Subsurface Weight", "spec": "Specular IOR Level"}[k]].default_value = v
    return m


def shader(m):
    return next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")


def glow(m, color, seen, given):
    """Light of its own: `seen` by the eye, `given` to the things around."""
    nt, b = m.node_tree, shader(m)
    b.inputs["Emission Color"].default_value = color
    lp, a, mix = nt.nodes.new("ShaderNodeLightPath"), nt.nodes.new("ShaderNodeMath"), nt.nodes.new("ShaderNodeMix")
    a.operation = "MAXIMUM"
    mix.data_type = "FLOAT"
    mix.inputs[2].default_value, mix.inputs[3].default_value = given, seen
    nt.links.new(lp.outputs["Is Camera Ray"], a.inputs[0])
    nt.links.new(lp.outputs["Is Transmission Ray"], a.inputs[1])
    nt.links.new(a.outputs[0], mix.inputs[0])
    nt.links.new(mix.outputs[0], b.inputs["Emission Strength"])
    return m


HEAT = [(0, "#A3B100", 1), (1.6, "#CFDE00", 1), (3.6, "#E4F21A", 1.05), (6.2, "#EEFB34", 1.2), (9.5, "#FCFF7A", 1.45)]  # field units from the edge: the colour there, how strong


def heat(outline, seen, given):
    """The light within the lightning: a picture of how far each place of it is from its edge."""
    n = 420
    v = ((np.arange(n) + .5) / n * 100).astype(np.float32)
    x, y = np.meshgrid(v, v)
    far, inside = np.full((n, n), 1e9, np.float32), np.zeros((n, n), bool)
    for (ax, ay), (bx, by) in zip(outline, outline[1:] + outline[:1]):
        dx, dy = bx - ax, by - ay
        if dx * dx + dy * dy < 1e-9:
            continue
        t = np.clip(((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy), 0, 1)
        far = np.minimum(far, np.hypot(x - ax - t * dx, y - ay - t * dy))
        if ay != by:
            inside ^= ((ay > y) != (by > y)) & (x < (bx - ax) * (y - ay) / (by - ay) + ax)
    far = np.where(inside, far, 0)
    px = np.ones((n, n, 4), np.float32)
    for c in range(3):
        px[..., c] = np.interp(far, [d for d, _, _ in HEAT], [lin(h)[c] * k for _, h, k in HEAT])
    im = bpy.data.images.new("heat", n, n, float_buffer=True)
    im.colorspace_settings.name = "Non-Color"
    im.pixels.foreach_set(px[::-1].ravel())
    m = glow(matter("bed", (0, 0, 0, 1), rough=.6, spec=0), (1, 1, 1, 1), seen, given)
    nt = m.node_tree
    at, mul, tex = nt.nodes.new("ShaderNodeTexCoord"), nt.nodes.new("ShaderNodeVectorMath"), nt.nodes.new("ShaderNodeTexImage")
    mul.operation = "MULTIPLY_ADD"
    mul.inputs[1].default_value, mul.inputs[2].default_value = (.1, .1, 0), (.5, .5, 0)
    tex.image = im
    nt.links.new(at.outputs["Object"], mul.inputs[0])
    nt.links.new(mul.outputs[0], tex.inputs["Vector"])
    nt.links.new(tex.outputs["Color"], shader(m).inputs["Emission Color"])
    return m


def lamp(at, w, h, power, aim=(0, 0, 0), color=(1, 1, 1)):
    d = bpy.data.lights.new("lamp", "AREA")
    d.shape, d.size, d.size_y, d.energy, d.color = "RECTANGLE", w, h, power, color
    ob = bpy.data.objects.new("lamp", d)
    bpy.context.collection.objects.link(ob)
    ob.location = at
    ob.rotation_euler = (Vector(aim) - Vector(at)).to_track_quat("-Z", "Y").to_euler()
    ob.visible_camera = False


# ---- the thing -------------------------------------------------------------------------------------------

def thing():
    x0, x1, y0, y1, f, r = 11, 89, 3, 97, 24, 8.5
    dark = matter("dark", lin(OPT["dark"]), rough=float(OPT["rough"]), coat=.5, coat_rough=.42)
    # the lightning, from the upper edge of the sheet to the lower
    a = [(41.5, y0), (19.5, 54.5), (39.5, 54.5), (27, y1)]
    b = [(57, y0), (48.5, 41), (71, 41), (43.5, y1)]
    g, q = 1.15, 1.75
    depth, edge = 1.15, .17
    slab("left", ring([(x0, y0, r)] + [(x - g, y, q) for x, y in a] + [(x0, y1, r)]), depth, edge, 0, dark)
    slab("right", ring([(b[0][0] + g, y0, q), (x1 - f, y0, 2.5), (x1, y0 + f, 2.5), (x1, y1, r)] + [(x + g, y, q) for x, y in reversed(b[1:])]), depth, edge, 0, dark)
    # the lightning lies in a channel: under it the sheet is whole
    floor = -.12
    slab("under", ring([(x0 + .15, y0 + .15, r), (x1 - f, y0 + .15, 2.5), (x1 - .15, y0 + f, 2.5), (x1 - .15, y1 - .15, r), (x0 + .15, y1 - .15, r)]), depth / 2 + floor, .12, (floor - depth / 2) / 2, dark)
    # clear lemon outside; within it a light, hot in the middle and deeper to the edges
    outline = [(x, y, 2.6) for x, y in a[:1] + b + a[:0:-1]]
    top = depth / 2 + float(OPT["rise"])
    thick = top - floor - .01
    clear = matter("shell", lin("#F6FC8C"), rough=.03, clear=1, ior=1.4, coat=.7, coat_rough=.015)
    shell = slab("shell", ring(outline), thick, .28, top - thick / 2, clear, 16)
    shell.visible_shadow = False
    tall = thick - float(OPT["deep"]) - .03
    slab("bed", ring([(x, y, 2.4) for x, y, _ in outline]), tall, .02, top - float(OPT["deep"]) - tall / 2, heat(bolt.flat(outline, 16), float(OPT["seen"]), 6), 1)
    # what the lightning throws on the sheet: a light of its shape over it, itself unseen
    halo = slab("halo", ring(outline), .02, .004, top + float(OPT["high"]), glow(matter("halo", (0, 0, 0, 1), rough=1, spec=0), lin("#E4F21A"), 0, float(OPT["halo"])), 1)
    halo.visible_camera = halo.visible_transmission = halo.visible_shadow = halo.visible_glossy = False
    # the folded corner
    turn = matter("flap", lin(OPT["flap"]), rough=.36, coat=.5, coat_rough=.2)
    p0, p1 = Vector(P((x1 - f, y0))), Vector(P((x1, y0 + f)))
    away = Vector((p0.y - p1.y, p1.x - p0.x)).normalized()
    if away.dot(Vector(P((x1 - f, y0 + f))) - p0) < 0:
        away = -away

    def height(x, y):
        d = max(0, (Vector((x, y)) - p0).dot(away)) / 1.77
        return depth / 2 + .10 + .40 * math.sin(min(1, d) * math.pi * .62)
    tri = ring([(x1 - f + .6, y0 + .3, 1.6), (x1 - .3, y0 + f - .6, 1.6), (x1 - f + .6, y0 + f - .6, 6)], 14)
    leaf("flap", tri, .2, .095, height, turn)


for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)
sc = bpy.context.scene
ROOT = bpy.data.objects.new("root", None)
sc.collection.objects.link(ROOT)
thing()
if OPT["view"] == "turned":
    ROOT.rotation_euler = (Matrix.Rotation(math.radians(-14), 3, "X") @ Matrix.Rotation(math.radians(21), 3, "Y") @ Matrix.Rotation(math.radians(-6.5), 3, "Z")).to_euler()
bpy.context.view_layer.update()

lamp((-7, 9, 12), 9, 9, 1100)
lamp((12, -2, 8), 7, 9, float(OPT["sheen"]))
lamp((-13, -3, 4), 1.6, 13, 420)
lamp((0, 15, 2), 15, 2.5, 1700)
lamp((2, -13, 5), 12, 1.6, 260)
lamp((14, 1, .5), 1.6, 15, 900)  # the line of light along the right edge
w = sc.world = bpy.data.worlds.new("w")
w.use_nodes = True
bg = next(n for n in w.node_tree.nodes if n.type == "BACKGROUND")
lp, mix = w.node_tree.nodes.new("ShaderNodeLightPath"), w.node_tree.nodes.new("ShaderNodeMix")
mix.data_type = "FLOAT"
mix.inputs[2].default_value, mix.inputs[3].default_value = .30, .8
w.node_tree.links.new(lp.outputs["Transmission Depth"], mix.inputs[0])
w.node_tree.links.new(mix.outputs[0], bg.inputs["Strength"])
bg.inputs["Color"].default_value = (1, 1, 1, 1)

# the camera stands far off; the thing is fitted to the picture by its own outline
cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
sc.collection.objects.link(cam)
sc.camera = cam
D, FILL = 44, .985
dg = bpy.context.evaluated_depsgraph_get()
pts = [o.matrix_world @ v.co for o in sc.objects if o.type == "MESH" for v in o.evaluated_get(dg).data.vertices]
u, v = [p.x / (D - p.z) for p in pts], [p.y / (D - p.z) for p in pts]
cam.location = (0, 0, D)
span = max(max(u) - min(u), max(v) - min(v))
cam.data.sensor_width = 24
cam.data.lens = 24 / span * FILL
cam.data.shift_x, cam.data.shift_y = (max(u) + min(u)) / 2 / span * FILL, (max(v) + min(v)) / 2 / span * FILL

r = sc.render
r.engine = "CYCLES"
r.resolution_x = r.resolution_y = int(OPT["size"])
r.film_transparent = True
r.image_settings.file_format, r.image_settings.color_mode = "PNG", "RGBA"
r.filepath = OUT
c = sc.cycles
c.samples, c.use_denoising, c.max_bounces, c.transmission_bounces, c.glossy_bounces, c.sample_clamp_indirect = int(OPT["samples"]), True, 64, 64, 12, 8
pr = bpy.context.preferences.addons["cycles"].preferences
for kind in ("OPTIX", "CUDA", "METAL"):
    try:
        pr.compute_device_type = kind
    except TypeError:
        continue
    pr.get_devices()
    for d in pr.devices:
        d.use = d.type == kind
    c.device = "GPU"
    break
sc.view_settings.view_transform = "Khronos PBR Neutral"
bpy.ops.render.render(write_still=True)
print("DONE", OUT)
