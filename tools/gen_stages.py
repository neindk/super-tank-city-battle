#!/usr/bin/env python3
"""Generate the 35 original campaign stages for Super Tank City Battle.

Each map is a 26x26 grid of 8x8 px sub-cells ('.' empty, 'B' brick, 'S' steel,
'W' water, 'T' trees, 'I' ice, 'G' brush). The base eagle and its brick ring occupy the
reserved bottom-centre area (cols 11..14, rows 23..25) and are inserted by the
game loader, so that area is always cleared here.

Every generated map is validated with a tank-sized flood fill (tanks are 2x2
cells and move on the 8 px grid) so that, ignoring bricks, all three enemy
spawn points and the player start can reach the base approach and each other.

Run: python3 tools/gen_stages.py
"""

from collections import deque
import os
import random

N = 26
EMPTY, BRICK, STEEL, WATER, TREES, ICE, BRUSH = ".", "B", "S", "W", "T", "I", "G"

# Reserved base geometry (must match src/grid.rs)
BASE_RING = [(11, 23), (12, 23), (13, 23), (14, 23), (11, 24), (14, 24), (11, 25), (14, 25)]
BASE_CELLS = [(12, 24), (13, 24), (12, 25), (13, 25)]
SPAWNS = [(0, 0), (12, 0), (24, 0)]
PLAYER_START = (8, 24)  # anchor cell of the 2x2 tank at (64, 192)
BASE_ATTACK = [(11, 20), (12, 20), (13, 20), (11, 21), (12, 21), (13, 21)]


class Map:
    def __init__(self):
        self.g = [[EMPTY] * N for _ in range(N)]

    def fill(self, x0, y0, x1, y1, ch):
        if x0 > x1:
            x0, x1 = x1, x0
        if y0 > y1:
            y0, y1 = y1, y0
        for y in range(max(0, y0), min(N - 1, y1) + 1):
            for x in range(max(0, x0), min(N - 1, x1) + 1):
                self.g[y][x] = ch

    def h(self, y, x0, x1, ch):
        self.fill(x0, y, x1, y, ch)

    def v(self, x, y0, y1, ch):
        self.fill(x, y0, x, y1, ch)

    def box(self, x0, y0, x1, y1, ch):
        self.h(y0, x0, x1, ch)
        self.h(y1, x0, x1, ch)
        self.v(x0, y0, y1, ch)
        self.v(x1, y0, y1, ch)

    def blk(self, x0, y0, w, h, ch):
        self.fill(x0, y0, x0 + w - 1, y0 + h - 1, ch)

    def sym_fill(self, x0, y0, x1, y1, ch):
        """Fill a block and its left-right mirror."""
        self.fill(x0, y0, x1, y1, ch)
        self.fill(N - 1 - x1, y0, N - 1 - x0, y1, ch)

    def sym_h(self, y, x0, x1, ch):
        self.h(y, x0, x1, ch)
        self.h(y, N - 1 - x1, N - 1 - x0, ch)

    def sym_v(self, x, y0, y1, ch):
        self.v(x, y0, y1, ch)
        self.v(N - 1 - x, y0, y1, ch)

    def clean_reserved(self):
        for (sx, sy) in SPAWNS:
            self.fill(sx, sy, sx + 1, sy + 1, EMPTY)
        self.fill(PLAYER_START[0], PLAYER_START[1], PLAYER_START[0] + 1, PLAYER_START[1] + 1, EMPTY)
        self.fill(11, 23, 14, 25, EMPTY)

    def rows(self):
        rows = []
        for row in self.g:
            rows.append("".join(EMPTY if x == "E" else c for x, c in enumerate(row)))
        return rows


def validate(m):
    """Hard flood fill: bricks, steel, water and the base block tanks."""
    m.clean_reserved()
    g = [row[:] for row in m.g]
    for (x, y) in BASE_RING:
        g[y][x] = BRICK
    for (x, y) in BASE_CELLS:
        g[y][x] = "E"  # solid base marker

    blocked = {BRICK, STEEL, WATER, "E"}

    def anchor_ok(cx, cy):
        if not (0 <= cx <= N - 2 and 0 <= cy <= N - 2):
            return False
        for yy in (cy, cy + 1):
            for xx in (cx, cx + 1):
                if g[yy][xx] in blocked:
                    return False
        return True

    def reach(start):
        if not anchor_ok(*start):
            return set()
        seen = {start}
        q = deque([start])
        while q:
            cx, cy = q.popleft()
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                nxt = (cx + dx, cy + dy)
                if nxt not in seen and anchor_ok(*nxt):
                    seen.add(nxt)
                    q.append(nxt)
        return seen

    start = reach(PLAYER_START)
    for sp in SPAWNS:
        if sp not in start:
            return False
    if not any(a in start for a in BASE_ATTACK):
        return False
    return True


# --------------------------------------------------------------------------
# Generators. Each returns a Map; `rnd` is a random.Random instance.
# --------------------------------------------------------------------------

def fam_pillars(rnd, ch=BRICK, cols=(4, 8), center=True):
    m = Map()
    for x in cols:
        y = rnd.randint(3, 6)
        while y < 20:
            ln = rnd.randint(3, 6)
            y1 = min(20, y + ln - 1)
            m.sym_v(x, y, y1, ch)
            y = y1 + rnd.randint(2, 4)
    for _ in range(rnd.randint(2, 4)):
        y = rnd.randint(4, 19)
        x0 = rnd.randint(1, 5)
        x1 = x0 + rnd.randint(2, 4)
        m.sym_h(y, x0, x1, BRICK)
    if center:
        style = rnd.randint(0, 2)
        if style == 0:
            m.blk(11, rnd.randint(6, 9), 4, 4, BRICK)
            m.blk(12, 0, 0, 0, BRICK)
            y = rnd.randint(6, 9)
            m.fill(12, y + 1, 13, y + 2, EMPTY)  # hole in the middle
        elif style == 1:
            m.box(11, rnd.randint(5, 8), 14, rnd.randint(12, 14), BRICK)
        else:
            m.sym_h(rnd.randint(6, 10), 10, 12, BRICK)
    return m


def fam_blocks(rnd, ch=BRICK, steel_chance=0.0):
    m = Map()
    # coarse 3x3 cell blocks on half columns 1,5,9 and rows 3,7,11,15
    positions = []
    for gx in (1, 5, 9):
        for gy in (3, 6, 9, 12, 15, 18):
            positions.append((gx, gy))
    rnd.shuffle(positions)
    count = rnd.randint(9, 13)
    for (gx, gy) in positions[:count]:
        w = rnd.choice([2, 2, 3, 4])
        h = rnd.choice([2, 2, 3, 4])
        c = STEEL if rnd.random() < steel_chance else ch
        m.sym_fill(gx, gy, gx + w - 1, gy + h - 1, c)
    # center bridge / crown
    if rnd.random() < 0.7:
        y = rnd.randint(4, 9)
        m.fill(10, y, 15, y + 1, BRICK if ch == BRICK else ch)
        m.fill(11, y, 14, y, EMPTY) if rnd.random() < 0.5 else None
    return m


def fam_bands(rnd, ch=BRICK, water_rows=0):
    m = Map()
    ys = [3, 6, 9, 12, 15, 18]
    rnd.shuffle(ys)
    for y in sorted(ys[:4]):
        gap_center = rnd.choice([True, False])
        if gap_center:
            # walls from the edges leaving the middle (cols 10..15) open
            x1 = rnd.randint(7, 9)
            m.sym_h(y, 0, x1, ch)
            if rnd.random() < 0.4:
                m.sym_h(y, x1 - rnd.randint(1, 2), x1, STEEL)
        else:
            # centre wall with side gaps
            x0 = rnd.randint(2, 4)
            x1 = rnd.randint(11, 12)
            m.h(y, x0, x1, ch)
            m.h(y, N - 1 - x1, N - 1 - x0, ch)
        if rnd.random() < 0.35:
            # double thickness
            m.sym_h(y + 1, 0, rnd.randint(6, 9), ch)
    for _ in range(water_rows):
        y = rnd.randint(5, 17)
        m.sym_fill(1, y, 3, y + 1, WATER)
    return m


def fam_lakes(rnd, ch=BRICK, bridge=BRICK):
    m = Map()
    # symmetric water lakes with a bridge gap and steel rim
    for _ in range(rnd.randint(2, 3)):
        y0 = rnd.randint(3, 13)
        y1 = y0 + rnd.randint(3, 5)
        x0 = rnd.randint(1, 3)
        x1 = rnd.randint(6, 8)
        m.sym_fill(x0, y0, x1, y1, WATER)
        # bridge across the lake
        by = rnd.randint(y0 + 1, y1 - 1)
        m.sym_fill(x0, by, x1, by + 0, bridge)
        # steel rim on the inner side
        if rnd.random() < 0.7:
            m.sym_v(x1 + 1, y0, y1, STEEL)
    # central pool or brick island
    if rnd.random() < 0.5:
        m.box(10, 7, 15, 13, ch)
        m.fill(11, 8, 14, 12, WATER)
    else:
        m.fill(11, rnd.randint(5, 8), 14, rnd.randint(11, 14), ch)
    return m


def fam_forest(rnd, ch=BRICK):
    m = Map()
    for _ in range(rnd.randint(3, 5)):
        cx = rnd.randint(2, 11)
        cy = rnd.randint(3, 17)
        rx = rnd.randint(2, 4)
        ry = rnd.randint(2, 4)
        for y in range(cy - ry, cy + ry + 1):
            for x in range(cx - rx, cx + rx + 1):
                if 0 <= x < N and 0 <= y < 22 and (x - cx) ** 2 + (y - cy) ** 2 <= rx * rx + 1:
                    m.g[y][x] = TREES
                    m.g[y][min(N - 1, N - 1 - x)] = TREES
    # brick fences with gaps
    for _ in range(rnd.randint(2, 4)):
        y = rnd.randint(4, 19)
        x0 = rnd.randint(1, 5)
        x1 = x0 + rnd.randint(3, 6)
        m.sym_h(y, x0, x1, ch)
    if rnd.random() < 0.6:
        m.sym_v(rnd.choice([5, 6, 9]), rnd.randint(5, 9), rnd.randint(13, 18), ch)
    return m


def fam_ice(rnd, ch=BRICK):
    m = Map()
    # ice patches: corners and sometimes the centre
    w = rnd.randint(4, 6)
    h = rnd.randint(4, 6)
    m.sym_fill(0, 21 - h, w, 21, ICE)  # bottom corners (above player start row)
    if rnd.random() < 0.7:
        m.sym_fill(0, 2, w - 1, 2 + h - 1, ICE)
    if rnd.random() < 0.6:
        m.fill(10, 10, 15, 14, ICE)
    # steel pillars and brick bars mixed in
    for _ in range(rnd.randint(2, 3)):
        x = rnd.choice([4, 7, 10])
        y0 = rnd.randint(4, 9)
        m.sym_v(x, y0, y0 + rnd.randint(3, 6), STEEL)
    for _ in range(rnd.randint(2, 4)):
        y = rnd.randint(4, 18)
        x0 = rnd.randint(1, 5)
        m.sym_h(y, x0, x0 + rnd.randint(2, 5), ch)
    return m


def fam_fort(rnd, ch=BRICK, steel=True):
    m = Map()
    # steel gate posts guarding the base approach
    gate_y0 = rnd.randint(15, 17)
    m.sym_v(9, gate_y0, 21, STEEL if steel else ch)
    if rnd.random() < 0.7:
        m.sym_v(13 - 0, gate_y0, gate_y0 + 1, STEEL) if False else None
    # upper brick maze
    ys = rnd.sample([3, 5, 7, 9, 11, 13], 3)
    for y in sorted(ys):
        x1 = rnd.randint(6, 9)
        m.sym_h(y, rnd.randint(0, 2), x1, ch)
    for _ in range(rnd.randint(2, 4)):
        x = rnd.choice([2, 5, 8])
        m.sym_v(x, rnd.randint(3, 8), rnd.randint(9, 13), ch)
    # horizontal steel guard above the ring (with a gap to walk/drive around)
    if steel:
        gy = rnd.choice([17, 18, 19])
        side = rnd.choice([0, 1])
        if side == 0:
            m.sym_h(gy, 4, 8, STEEL)
        else:
            m.sym_h(gy, 1, 4, STEEL)
    return m


def fam_maze(rnd, ch=BRICK, alt=STEEL):
    m = Map()
    # comb maze: vertical walls on odd columns, gaps alternating top/bottom
    xs = rnd.sample([2, 4, 6, 8, 10], rnd.randint(3, 5))
    for i, x in enumerate(sorted(xs)):
        gap_top = i % 2 == 0
        top = rnd.randint(3, 6)
        bot = rnd.randint(15, 19)
        if gap_top:
            m.sym_v(x, top, bot, ch)
        else:
            m.sym_v(x, 0 + rnd.randint(0, 2), bot, ch)
            m.sym_v(x, top, 0 + 2, ch) if False else None
    # horizontal connectors
    for _ in range(rnd.randint(2, 4)):
        y = rnd.randint(5, 18)
        x0 = rnd.randint(2, 6)
        m.sym_h(y, x0, x0 + rnd.randint(2, 4), ch)
    # a few steel accents
    for _ in range(rnd.randint(1, 3)):
        x = rnd.choice([3, 7, 10])
        y = rnd.randint(5, 16)
        m.sym_v(x, y, y + 1, alt)
    return m


def fam_rings(rnd, outer=BRICK, inner=BRICK, mid=None):
    m = Map()
    cx0, cy0, cx1, cy1 = 12, 11, 13, 12  # center 2x2 around (12..13, 11..12)
    rings = [(5, outer), (9, mid), (13, inner)]
    for radius, ch in rings:
        if ch is None or rnd.random() < 0.15:
            continue
        x0, y0, x1, y1 = cx0 - radius, cy0 - radius, cx1 + radius, cy1 + radius
        # draw ring clamped, then cut 2-cell gaps on random sides
        gx0, gy0 = max(0, x0), max(0, y0)
        gx1, gy1 = min(N - 1, x1), min(N - 1, y1)
        for (yy, xx) in [(gy0, x) for x in range(gx0, gx1 + 1)] + \
                        [(gy1, x) for x in range(gx0, gx1 + 1)] + \
                        [(y, gx0) for y in range(gy0, gy1 + 1)] + \
                        [(y, gx1) for y in range(gy0, gy1 + 1)]:
            if 0 <= xx < N and 0 <= yy < N:
                m.g[yy][xx] = ch
        # carve gaps
        gaps = rnd.sample([0, 1, 2, 3], rnd.randint(2, 3))
        for side in gaps:
            if side == 0 and gy0 + 1 < N and gy0 >= 0:  # top
                gx = rnd.randint(gx0 + 1, max(gx0 + 1, gx1 - 3))
                m.fill(gx, gy0, gx + 1, gy0, EMPTY)
            elif side == 1 and gy1 >= 0:  # bottom
                gx = rnd.randint(gx0 + 1, max(gx0 + 1, gx1 - 3))
                m.fill(gx, gy1, gx + 1, gy1, EMPTY)
            elif side == 2:  # left
                gy = rnd.randint(gy0 + 1, max(gy0 + 1, gy1 - 3))
                m.fill(gx0, gy, gx0, gy + 1, EMPTY)
            elif side == 3:  # right
                gy = rnd.randint(gy0 + 1, max(gy0 + 1, gy1 - 3))
                m.fill(gx1, gy, gx1, gy + 1, EMPTY)
    # center core
    m.fill(cx0, cy0, cx1, cy1, rnd.choice([BRICK, STEEL]))
    return m


def fam_rivers(rnd, ch=WATER, edge=BRICK):
    m = Map()
    lanes = rnd.sample([4, 6, 8], 2)
    for x in sorted(lanes):
        y0 = rnd.randint(2, 5)
        y1 = rnd.randint(15, 19)
        m.sym_v(x, y0, y1, ch)
        # wooden/steel bridges (gaps) across the river
        for _ in range(rnd.randint(1, 2)):
            by = rnd.randint(y0 + 2, max(y0 + 2, y1 - 3))
            m.sym_v(x, by, by + 1, EMPTY)
    for _ in range(rnd.randint(2, 4)):
        y = rnd.randint(4, 19)
        x0 = rnd.randint(1, 4)
        x1 = x0 + rnd.randint(2, 4)
        m.sym_h(y, x0, x1, edge)
    if rnd.random() < 0.6:
        m.fill(11, rnd.randint(5, 9), 14, rnd.randint(13, 15), edge)
    return m


def fam_zigzag(rnd, ch=BRICK, accent=STEEL):
    m = Map()
    # mirrored staircases from top corners toward the centre
    x = 1
    y = 3
    step = 0
    mat = ch
    while x < 10 and y < 19:
        m.sym_fill(x, y, x + 1, y + 1, mat)
        x += 2
        y += 2
        step += 1
        if step % 2 == 0:
            mat = ch if mat == accent else accent
    # diagonal the other way too
    x = 2
    y = 17
    while x < 10 and y > 3:
        m.sym_fill(x, y, x, y, ch)
        m.sym_fill(25 - x, y, 25 - x, y, ch)
        x += 2
        y -= 2
    # center column accent
    if rnd.random() < 0.7:
        y = rnd.randint(4, 8)
        m.fill(11, y, 14, y + 1, rnd.choice([ch, accent]))
    return m


def fam_checker(rnd, ch=BRICK, alt=None, density=0.55):
    m = Map()
    for gy in range(0, 5):
        for gx in range(0, 4):
            if (gx + gy) % 2 == 0 and rnd.random() < density:
                x = gx * 4 + rnd.choice([0, 1])
                y = gy * 4 + rnd.randint(2, 3)
                mat = ch
                if alt and rnd.random() < 0.3:
                    mat = alt
                m.sym_fill(x, y, x + 1, y + 1, mat)
    return m


def sprinkle(m, rnd, ch, count, x_range=(1, 10), y_range=(2, 20), size=(2, 2)):
    for _ in range(count):
        x = rnd.randint(*x_range)
        y = rnd.randint(*y_range)
        w = rnd.randint(size[0], size[1])
        h = rnd.randint(size[0], size[1])
        # do not overwrite water/steel/trees/ice already placed
        ok = True
        for yy in range(y, y + h):
            for xx in range(x, x + w):
                if m.g[yy][xx] != EMPTY:
                    ok = False
        if ok:
            m.sym_fill(x, y, x + w - 1, y + h - 1, ch)


def forest_blob(m, rnd, count):
    for _ in range(count):
        cx = rnd.randint(2, 11)
        cy = rnd.randint(4, 17)
        rx = rnd.randint(1, 3)
        ry = rnd.randint(1, 3)
        for y in range(cy - ry, cy + ry + 1):
            for x in range(cx - rx, cx + rx + 1):
                if 0 <= x < N and 0 <= y < 22 and m.g[y][x] == EMPTY:
                    if (x - cx) ** 2 + (y - cy) ** 2 <= rx * rx + 1:
                        m.g[y][x] = TREES
                        m.g[y][N - 1 - x] = TREES


def brush_blob(m, rnd, count):
    """Scatter brush patches on empty cells only (mirrored, never overwriting
    existing terrain or reserved areas). Brush hides tanks and is cut away by
    3+ star shells."""
    placed = 0
    for _ in range(count):
        cx = rnd.randint(1, 10)
        cy = rnd.randint(3, 19)
        rx = rnd.randint(1, 3)
        ry = rnd.randint(1, 2)
        for y in range(cy - ry, cy + ry + 1):
            for x in range(cx - rx, cx + rx + 1):
                mx = N - 1 - x
                if 0 <= x < N and 0 <= y < 22 and (x - cx) ** 2 + (y - cy) ** 2 <= rx * rx + 1:
                    if m.g[y][x] == EMPTY and m.g[y][mx] == EMPTY:
                        m.g[y][x] = BRUSH
                        m.g[y][mx] = BRUSH
                        placed += 1
    # Dense forest maps may have no room for a blob: scatter tufts instead.
    if placed == 0:
        for _ in range(count * 8):
            x = rnd.randint(1, 10)
            y = rnd.randint(3, 19)
            mx = N - 1 - x
            if m.g[y][x] == EMPTY and m.g[y][mx] == EMPTY:
                m.g[y][x] = BRUSH
                m.g[y][mx] = BRUSH


def ice_patch(m, rnd, x0, y0, x1, y1):
    for y in range(y0, min(22, y1) + 1):
        for x in range(x0, x1 + 1):
            if m.g[y][x] == EMPTY:
                m.g[y][x] = ICE
                m.g[y][N - 1 - x] = ICE


def cell_count(m):
    return sum(1 for row in m.g for c in row if c != EMPTY)


def ensure_center_cover(m):
    """Guarantee brick cover in the two centre columns above the base:
    - a mid-field block so enemies cannot fire straight from the top spawns
      into the base fort;
    - a low roof just above the fort so an enemy dropping down the centre lane
      has to spend shots breaking through before it can hit the eagle.
    """
    has_mid = any(m.g[y][12] in (BRICK, STEEL) or m.g[y][13] in (BRICK, STEEL) for y in range(2, 14))
    if not has_mid:
        m.fill(11, 9, 14, 10, BRICK)
    has_roof = any(m.g[y][12] in (BRICK, STEEL) or m.g[y][13] in (BRICK, STEEL) for y in range(15, 22))
    if not has_roof:
        # Two cells wide directly above the eagle, leaving a 2-cell corridor on
        # each side for tanks to pass.
        m.fill(12, 19, 13, 19, BRICK)


def furnish_bricks(m, rnd, count):
    """Add small mirrored brick blocks in empty space to fill out sparse maps."""
    placed = 0
    tries = 0
    while placed < count and tries < 120:
        tries += 1
        x = rnd.randint(1, 9)
        y = rnd.randint(3, 19)
        w = rnd.choice([1, 2, 2, 3])
        h = rnd.choice([1, 2, 2])
        cells = [(xx, yy) for yy in range(y, min(22, y + h)) for xx in range(x, x + w)]
        if not cells:
            continue
        if all(m.g[yy][xx] == EMPTY and m.g[yy][N - 1 - xx] == EMPTY for xx, yy in cells):
            for xx, yy in cells:
                m.g[yy][xx] = BRICK
                m.g[yy][N - 1 - xx] = BRICK
            placed += 1
    return placed


# Stage blueprints ---------------------------------------------------------

def build_stage(idx, rnd):
    """idx is 0-based. Returns Map or None (invalid, caller retries)."""
    s = idx + 1
    plan = [
        # (family, kwargs)
        ("pillars", dict(cols=(4, 8), center=True)),
        ("blocks", dict(ch=BRICK)),
        ("bands", dict(ch=BRICK)),
        ("forest", dict()),
        ("lakes", dict()),
        ("pillars", dict(cols=(3, 7, 10), center=True)),
        ("maze", dict()),
        ("ice", dict()),
        ("rivers", dict(ch=WATER, edge=BRICK)),
        ("rings", dict(outer=BRICK, mid=None, inner=BRICK)),
        ("fort", dict(steel=True)),
        ("zigzag", dict()),
        ("checker", dict()),
        ("bands", dict(ch=BRICK, water_rows=2)),
        ("maze", dict()),
        ("forest", dict()),
        ("rings", dict(outer=STEEL, mid=None, inner=BRICK)),
        ("rivers", dict(ch=WATER, edge=BRICK)),
        ("fort", dict(steel=True)),
        ("zigzag", dict(accent=BRICK)),
        ("lakes", dict()),
        ("pillars", dict(cols=(5, 9), center=True)),
        ("maze", dict()),
        ("ice", dict()),
        ("rings", dict(outer=BRICK, mid=WATER, inner=STEEL)),
        ("checker", dict(alt=STEEL)),
        ("rivers", dict(ch=WATER, edge=STEEL)),
        ("bands", dict(ch=STEEL)),
        ("forest", dict()),
        ("lakes", dict(bridge=BRICK)),
        ("zigzag", dict(accent=STEEL)),
        ("maze", dict(alt=WATER)),
        ("rings", dict(outer=STEEL, mid=WATER, inner=BRICK)),
        ("fort", dict(steel=True)),
        ("bands", dict(ch=BRICK, water_rows=3)),
    ]
    fam, kw = plan[idx]
    fn = globals()["fam_" + fam]
    m = fn(rnd, **kw)

    # Light decorations for variety on some stages.
    if fam in ("pillars", "bands", "blocks", "checker", "fort") and rnd.random() < 0.55:
        forest_blob(m, rnd, rnd.randint(1, 3))
    if fam in ("blocks", "bands", "checker", "zigzag", "lakes") and s % 4 == 0:
        ice_patch(m, rnd, 0, 18, rnd.randint(3, 5), 21)
    if fam in ("maze", "rivers", "rings", "zigzag") and rnd.random() < 0.35:
        sprinkle(m, rnd, BRICK, rnd.randint(2, 4), size=(2, 3))
    if fam in ("lakes", "rivers") and rnd.random() < 0.4:
        forest_blob(m, rnd, rnd.randint(1, 2))
    if s >= 20 and rnd.random() < 0.5:
        sprinkle(m, rnd, STEEL, rnd.randint(1, 3), size=(1, 2))
    if idx == 0:
        # Stage 1: a small brick roof above the base fort so the opening
        # stage is forgiving while still teaching brick demolition.
        m.fill(11, 20, 14, 20, BRICK)
    ensure_center_cover(m)
    # Fill out sparse layouts (rings, rivers, ice maps) so every stage has
    # enough destructible cover to play with.
    cc = cell_count(m)
    if cc < 135:
        furnish_bricks(m, rnd, max(1, min(6, (135 - cc) // 9)))
    # Brush decoration uses its own RNG so existing stage layouts stay intact.
    brnd = random.Random(5150 + idx * 131)
    brush_blob(m, brnd, brnd.randint(1, 3))
    return m


def roster_for(idx):
    i = idx + 1
    f = min(7, i // 4 + (1 if i >= 2 else 0))
    p = min(6, max(0, (i - 4) // 4))
    a = min(7, max(0, (i - 8) // 4))
    b = 20 - f - p - a
    # stage 1 should be gentle
    if i == 1:
        b, f, p, a = 20, 0, 0, 0
    if i == 2:
        b, f, p, a = 18, 2, 0, 0
    if i == 3:
        b, f, p, a = 17, 3, 0, 0
    letters = ["B"] * b + ["F"] * f + ["P"] * p + ["A"] * a
    r = random.Random(7919 * i + 13)
    r.shuffle(letters)
    # the opening enemies are always basic (up to three) to ease the start
    for k in range(min(3, b)):
        if letters[k] != "B":
            j = letters.index("B", k)
            letters[k], letters[j] = letters[j], letters[k]
    return "".join(letters)


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    out_dir = os.path.join(root, "stages")
    os.makedirs(out_dir, exist_ok=True)
    for idx in range(35):
        rnd = random.Random(4242 + idx * 977)
        best = None
        for attempt in range(400):
            m = build_stage(idx, rnd)
            if validate(m):
                best = m
                break
        if best is None:
            raise SystemExit(f"could not generate valid stage {idx + 1}")
        rows = best.rows()
        text = [f"# stage {idx + 1:02d}", f"# roster: {roster_for(idx)}"] + rows
        with open(os.path.join(out_dir, f"stage_{idx + 1:02d}.txt"), "w") as fh:
            fh.write("\n".join(text) + "\n")
    print("generated 35 stages in", out_dir)


if __name__ == "__main__":
    main()
