"""How shuntvm works, in three scenes: Lexer, Yard, Vm. Timing and palette come from ../timeline.json.

All positions are in 1080p pixels, origin top left. Every scene plays `pi * r ^ 2` with r = 5.
"""
import json
import math
from pathlib import Path

import numpy as np
from manim import *
from manim.utils.rate_functions import unit_interval

TL = json.loads((Path(__file__).parent.parent / "timeline.json").read_text())
C = {k: ManimColor(v) for k, v in TL["palette"].items()}
SECS = {s["id"]: s["secs"] for s in TL["scenes"]}
RAIL = interpolate_color(C["line"], C["muted"], 0.35)
U = 8 / 1080
ROW, CHIP = 380, 132  # the yard's track, and the chip size in every scene
KIND = {"pi": "ident", "r": "ident", "*": "operator", "^": "operator", "2": "number"}
TAPE_Y = 430  # the row chips sit on at both cuts between scenes
INFIX = ["pi", "*", "r", "^", "2"]
RPN = ["pi", "r", "2", "^", "*"]
LEXED_X = [260 + 350 * i for i in range(5)]  # Lexer ends here, Yard opens here
TAPE_X = [960 + 170 * (i - 2) for i in range(5)]  # Yard ends here, Vm opens here


# --- the three easings -------------------------------------------------------
@unit_interval  # clamps t, as play() runs short animations past 1
def slide(t):  # rolling along a track
    return 4 * t**3 if t < 0.5 else 1 - (2 - 2 * t) ** 3 / 2


@unit_interval
def snap(t):  # arrives fast, overshoots, settles
    return 1 + 2.4 * (t - 1) ** 3 + 1.4 * (t - 1) ** 2


@unit_interval
def drop(t):  # accelerates into an impact
    return t**3


# --- drawing -----------------------------------------------------------------
def P(x, y):
    return np.array([(x - 960) * U, (540 - y) * U, 0])


def T(s, px, x, y, color="text", align="c", weight=NORMAL):
    """Text with an em of `px`, its cap height centred on y (so neighbours share a baseline)."""
    full = Text("H" + s, font=TL["font"], font_size=96, weight=weight, disable_ligatures=True)
    cap = full[0]
    full.scale(px * 0.73 * U / cap.height)  # JetBrains Mono cap height is 0.73em
    t = VGroup(*full[1:]).set_color(C[color])
    t.shift(UP * (P(0, y)[1] - cap.get_center()[1]))
    edge = {"c": t.get_center(), "l": t.get_left(), "r": t.get_right()}[align]
    return t.shift(RIGHT * (P(x, 0)[0] - edge[0]))


def box(w, h, color, fill=0.13, x=0, y=0):
    return RoundedRectangle(
        width=w * U, height=h * U, corner_radius=16 * U, stroke_color=color, stroke_width=3.5,
        fill_color=interpolate_color(C["panel"], color, fill), fill_opacity=1,
    ).move_to(P(x, y))


def cell(s, x, y, w=CHIP, h=CHIP, kind="number", px=68):
    b = box(w, h, C[kind], x=x, y=y)
    return VGroup(b, T(s, px, x, y, kind, weight=BOLD).move_to(b))


def chip(s, x, y=ROW):
    return cell(s, x, y, kind=KIND[s], px={"^": 100, "*": 84}.get(s, 68))


def line(*pts, color=RAIL):
    m = VMobject(stroke_color=color, stroke_width=4)
    return m.set_points_as_corners([P(*p) for p in pts])


def to(m, x, y, t=0.5, ease=slide):
    return m.animate(run_time=t, rate_func=ease).move_to(P(x, y))


def pop_in(m, t=0.3):
    return GrowFromCenter(m, run_time=t, rate_func=snap)


def shrink(*ms, t=0.25):
    return [ShrinkToCenter(m, run_time=t, rate_func=drop) for m in ms]


def morph(m, target, t=0.5, ease=slide):
    return Transform(m, target, run_time=t, rate_func=ease)


class Stage(Scene):
    id = name = ""

    def setup(self):
        yy, xx = np.mgrid[0:1080, 0:1920]
        d = np.clip(np.hypot((xx - 960) / 1150, (yy - 430) / 720), 0, 1)[..., None]
        lo, hi = (np.array(C[k].to_int_rgb(), float) for k in ("bg", "bgLift"))
        glow = lo + (hi * 1.12 - lo) * (np.cos(d * math.pi) + 1) / 2
        grain = np.random.default_rng(7).normal(0, 1.1, (1080, 1920, 1))
        bg = ImageMobject(np.clip(glow + grain, 0, 255).astype(np.uint8))
        bg.height = config.frame_height
        self.add(bg, T(self.name, 48, 110, 92, "text", "l", BOLD))

    def at(self, t):
        gap = t - self.renderer.time
        if gap < -0.02:
            print(f"LATE {self.name}: wanted {t}, at {self.renderer.time:.2f}")
        frames = round(gap * config.frame_rate)
        if frames > 0:
            self.wait(frames / config.frame_rate + 1e-6)  # manim floors to whole frames; don't lose one

    def hit(self, what):
        print(f"HIT {self.name} {self.renderer.time:.2f} {what}")

    def tear_down(self):
        self.at(SECS[self.id])


class Lexer(Stage):
    id, name = "lexer", "lexer"

    def construct(self):
        src = "pi * r ^ 2"
        tight, wide = [960 + 104 * (i - 4.5) for i in range(10)], [960 + 152 * (i - 4.5) for i in range(10)]
        full = T(src.replace(" ", ""), 172, 960, TAPE_Y, weight=BOLD)
        spots = [i for i, c in enumerate(src) if c != " "]
        for g, i in zip(full, spots):
            g.set_x(P(tight[i], 0)[0])
        strip = VGroup(*[
            Rectangle(width=105 * U, height=210 * U, stroke_width=0, fill_color=interpolate_color(C["panel"], C["line"], 0.5), fill_opacity=1)
            .move_to(P(x, TAPE_Y)) for x in tight
        ])
        for end, side in ((strip[0], LEFT), (strip[-1], RIGHT)):  # breathing room at both ends
            end.stretch_about_point(1.4, 0, end.get_edge_center(-side))
        self.add(strip, full)
        scan = Line(P(140, TAPE_Y - 160), P(140, TAPE_Y + 160), color=C["text"], stroke_width=8)

        self.at(0.6)  # First, the lexer.
        self.add(scan)
        self.play(scan.animate(run_time=0.4, rate_func=snap).move_to(P(172, TAPE_Y)))
        self.at(1.5)
        cells = VGroup(*[box(140, 210, C["line"], 0, x, TAPE_Y) for x in wide])
        self.play(morph(strip, cells, 0.6, snap),
                  *[g.animate(run_time=0.6, rate_func=snap).set_x(P(wide[i], 0)[0]) for g, i in zip(full, spots)])
        self.hit("string splits into characters")

        self.at(3.0)  # Text goes in. Tokens come out.
        groups, k = [], 0
        for tok, (a, b) in zip(INFIX, [(0, 1), (3, 3), (5, 5), (7, 7), (9, 9)]):
            glyphs = VGroup(*full[k:k + len(tok)])
            k += len(tok)
            col = C[KIND[tok]]
            self.play(scan.animate(run_time=0.3, rate_func=slide).set_x(P(wide[b] + 76, 0)[0]))
            frame = box(140 + 152 * (b - a), 210, col, x=(wide[a] + wide[b]) / 2, y=TAPE_Y)
            group = VGroup(frame, glyphs)
            self.remove(*full, *strip[a:b + 1])
            for c in strip[a:b + 1]:
                c.set_opacity(0)
            glyphs.set_color(col)
            groups.append(group)
            self.add(strip, *groups, *full[k:], scan)
            group.scale(1.14)
            self.play(group.animate(run_time=0.15, rate_func=drop).scale(1 / 1.14))
            self.hit(f"token stamped: {tok}")

        self.at(5.5)
        spaces = [strip[i] for i in (2, 4, 6, 8)]
        self.play(scan.animate(run_time=0.35, rate_func=drop).shift(RIGHT * 4), *shrink(*spaces))
        chips = [chip(s, x, TAPE_Y) for s, x in zip(INFIX, LEXED_X)]
        self.play(*[morph(g, c, 0.6, snap) for g, c in zip(groups, chips)])
        self.hit("tokens slide apart into chips")

        # Names. Numbers. Operators.
        for t, kind, word in ((7.0, "ident", "name"), (7.9, "number", "number"), (8.8, "operator", "operator")):
            self.at(t)
            mine = [i for i, s in enumerate(INFIX) if KIND[s] == kind]
            for i in mine:
                groups[i].scale(1.22)
            self.play(*[groups[i].animate(run_time=0.3, rate_func=snap).scale(1 / 1.22) for i in mine],
                      *[pop_in(T(word, 52, LEXED_X[i], 572, kind, weight=BOLD)) for i in mine])
            self.hit(f"labels: {word}")

        self.at(9.8)
        real = ['Identifier("pi")', "Op(Multiply)", 'Identifier("r")', "Op(Power)", "Number(2.0)"]
        for s, x in zip(real, LEXED_X):
            self.play(pop_in(T(s, 38, x, 668, "text"), 0.15))
        self.hit("real Rust tokens shown")


class Yard(Stage):
    id, name = "yard", "shunting yard"
    IN = [1150 + 160 * i for i in range(5)]
    OUT = [130 + 160 * i for i in range(5)]
    SLOT = [804, 662]

    def construct(self):
        ch = {s: chip(s, x, TAPE_Y) for s, x in zip(INFIX, LEXED_X)}
        self.add(*ch.values())
        queue = list(INFIX)
        roll = lambda t=0.5: [to(ch[s], self.IN[i], ROW, t) for i, s in enumerate(queue)]

        # Then, Dijkstra's shunting yard.
        self.at(0.5)
        self.play(*roll(0.8))
        self.hit("tokens line up on the input track")
        hi, lo, base = ROW - 80, ROW + 80, 884
        rails = VGroup(
            line((960, hi), (40, hi)), line((960, hi), (1880, hi)),
            line((960, base), (880, base), (880, lo), (40, lo)),
            line((960, base), (1040, base), (1040, lo), (1880, lo)),
        )
        self.play(*[Create(r, run_time=0.9, rate_func=slide) for r in rails])
        names = VGroup(T("output", 46, 64, 254, "muted", "l"), T("input", 46, 1856, 254, "muted", "r"),
                       T("operator stack", 46, 846, 733, "muted", "r"))
        self.play(*[pop_in(n) for n in names])
        self.hit("yard is built")

        # Names and numbers roll straight through.
        def through(s, slot, start, t=0.8):
            self.at(start)
            queue.remove(s)
            self.play(to(ch[s], self.OUT[slot], ROW, t), *roll(t))
            self.hit(f"{s} lands on output")

        def prec(n, y):
            return VGroup(T("precedence", 40, 1076, y, "muted", "l"), T(str(n), 72, 1345, y, "operator", "l", BOLD))

        through("pi", 0, 3.9)
        self.at(4.85)
        queue.remove("*")
        self.play(to(ch["*"], 960, ROW, 0.3), *roll(0.3))
        self.play(to(ch["*"], 960, self.SLOT[0], 0.25, drop))
        self.hit("* drops onto the stack")
        p6 = prec(6, self.SLOT[0])
        self.play(pop_in(p6, 0.2))
        through("r", 1, 5.65)

        # Operators wait their turn.
        self.at(6.9)
        queue.remove("^")
        self.play(to(ch["^"], 960, ROW, 0.4), *roll(0.4))
        p7 = prec(7, self.SLOT[1])
        self.play(pop_in(p7, 0.25))
        self.at(7.85)
        self.play(to(ch["^"], 960, self.SLOT[1], 0.25, drop))
        self.hit("^ drops on top of *")
        verdict = VGroup(T("7 > 6", 96, 1640, 700, "text", weight=BOLD), T("nothing pops", 46, 1640, 790, "muted"))
        self.at(8.5)
        self.play(pop_in(verdict[0]))
        self.hit("7 > 6")
        self.play(pop_in(verdict[1]))
        through("2", 2, 9.6)

        self.at(10.7)
        self.play(*shrink(*verdict, t=0.15))
        done = VGroup(T("input is empty", 46, 1640, 700, "text"), T("pop the top", 46, 1640, 770, "muted"))
        self.play(*[pop_in(d) for d in done])

        # Power binds tighter, so it leaves first.
        def leave(s, tag, slot, start):
            self.at(start)
            ch[s].scale(1.18)
            tag[1].scale(1.3)
            self.play(ch[s].animate(run_time=0.25, rate_func=snap).scale(1 / 1.18),
                      tag[1].animate(run_time=0.25, rate_func=snap).scale(1 / 1.3))
            self.play(to(ch[s], 960, ROW, 0.4), *shrink(tag))
            self.play(to(ch[s], self.OUT[slot], ROW, 0.45))
            self.hit(f"{s} leaves the stack, lands on output")

        leave("^", p7, 3, 11.9)
        leave("*", p6, 4, 14.0)

        self.at(15.9)
        self.play(*shrink(names, done), *[Uncreate(r, run_time=0.6, rate_func=slide) for r in rails])
        self.play(*[to(ch[s], x, TAPE_Y, 0.7) for s, x in zip(RPN, TAPE_X)])
        self.hit("output becomes the tape")
        self.play(pop_in(T("values first, then the operator that uses them", 46, 960, 600, "text")))
        self.hit("postfix caption")


class Vm(Stage):
    id, name = "vm", "stack machine"
    TAPE, WORK = 222, 402
    SLOT = [796, 676, 556]
    W, H = 600, 110

    def val(self, s, slot):
        return cell(s, 960, self.SLOT[slot], self.W, self.H, px=52)

    def construct(self):
        pi, r, two = "3.14159…", "5", "2"
        tape = [chip(s, x, TAPE_Y) for s, x in zip(RPN, TAPE_X)]
        self.add(*tape)

        # Now, the machine.
        self.at(0.3)
        self.play(*[to(c, x, self.TAPE, 0.6) for c, x in zip(tape, TAPE_X)])
        walls = VGroup(line((960, 866), (640, 866), (640, 480)), line((960, 866), (1280, 866), (1280, 480)))
        self.play(*[Create(w, run_time=0.6, rate_func=slide) for w in walls])
        self.hit("machine is built")
        stack_name = T("value stack", 46, 1320, 796, "muted", "l")
        vars_ = VGroup(T("variables", 46, 110, 616, "muted", "l"),
                       VGroup(T("pi", 46, 110, 706, "ident", "l", BOLD), T(pi, 46, 220, 706, "number", "l")),
                       VGroup(T("r", 46, 110, 796, "ident", "l", BOLD), T(r, 46, 220, 796, "number", "l")))
        head = box(160, 160, C["text"], x=TAPE_X[0], y=self.TAPE).set_fill(opacity=0)
        self.play(pop_in(stack_name), pop_in(vars_), pop_in(head))

        def spent(i):  # a used token stays on the tape, unlit
            c = tape[i]
            return c.animate(run_time=0.2, rate_func=slide).become(
                VGroup(box(CHIP, CHIP, C["line"], 0, TAPE_X[i], self.TAPE), c[1].copy().set_color(C["muted"])))

        # Push. Push. Push.
        stack = []
        for i, (s, t) in enumerate(((pi, 2.6), (r, 3.35), (two, 4.1))):
            self.at(t - 0.15)
            if i:
                self.play(to(head, TAPE_X[i], self.TAPE, 0.15))
            token, anims = tape[i].copy(), []
            if i < 2:
                row = vars_[i + 1].scale(1.15)
                anims = [row.animate(run_time=0.3, rate_func=snap).scale(1 / 1.15)]
            self.add(token)
            self.play(morph(token, self.val(s, i), 0.4, drop), spent(i), *anims)
            self.hit(f"push {s}")
            stack.append(token)

        def apply(i, lhs, rhs, res, w, start, gather):
            """Pop rhs, then lhs, meet the operator, push the result."""
            self.at(start - 0.25)
            self.play(to(head, TAPE_X[i], self.TAPE, 0.25))
            half = (w + CHIP) / 2 + 24
            rv, lv = stack.pop(), stack.pop()
            self.play(morph(rv, cell(rhs, 960 + CHIP + 24, self.WORK), 0.35, snap))
            self.hit(f"pop {rhs}")
            self.play(morph(lv, cell(lhs, 960 - half, self.WORK, w=w, px=52 if w > CHIP else 68), 0.35, snap))
            self.hit(f"pop {lhs}")
            op = tape[i].copy()
            self.add(op)
            self.play(to(op, 960, self.WORK, 0.3, drop), spent(i))
            self.hit(f"{RPN[i]} meets its operands")
            self.at(gather)
            self.play(*[to(m, 960, self.WORK, 0.2, drop) for m in (lv, rv, op)])
            out = cell(res, 960, self.WORK, self.W, self.H, px=52)
            self.remove(lv, rv, op)
            out.scale(0.8)
            self.play(out.animate(run_time=0.2, rate_func=snap).scale(1.25))
            self.play(to(out, 960, self.SLOT[len(stack)], 0.25, drop))
            self.hit(f"push {res}")
            stack.append(out)

        apply(3, r, two, "25", CHIP, 6.0, 7.2)  # Pop two. Push one.
        answer = repr(math.pi * 5.0**2)
        assert answer == "78.53981633974483"
        apply(4, pi, "25", answer, 300, 8.5, 9.8)

        # One stack. One answer.
        self.at(11.4)
        self.play(*shrink(head, stack_name, vars_), *[Uncreate(w, run_time=0.3, rate_func=slide) for w in walls])
        big = box(1360, 250, C["number"], 1, 960, 500)
        big = VGroup(big, T(answer, 122, 960, 500, "bg", weight=BOLD).move_to(big))
        self.play(morph(stack[0], big, 0.45, snap))
        self.hit("the answer")
        self.play(pop_in(T("pi * r ^ 2,  r = 5", 56, 960, 710, "text")))
