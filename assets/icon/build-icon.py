#!/usr/bin/env python3
"""Draws the Mecha icon, a cog-headed mechagnome on a gradient tile: writes icon.svg."""
import math, pathlib, re
W, C = 1024, 512

def closed(points): return "M" + "L".join(f"{x:.1f} {y:.1f}" for x, y in points) + "Z"
def squircle(r, n=5.0, cx=C, cy=C):
    p = []
    for i in range(360):
        a = math.radians(i); c, s = math.cos(a), math.sin(a)
        p.append((cx + r*math.copysign(abs(c)**(2/n), c), cy + r*math.copysign(abs(s)**(2/n), s)))
    return closed(p)
def soft_cog(cx, cy, r, amp, teeth, sharp=1.9):
    """A cog whose teeth are rounded, like something moulded."""
    p = []
    for i in range(1080):
        a = 2*math.pi*i/1080
        q = r + amp*math.tanh(sharp*math.cos(teeth*(a+math.pi/2)))/math.tanh(sharp)
        p.append((cx + q*math.cos(a), cy + q*math.sin(a)))
    return closed(p)
def shadow(d, dy, color, op, f="soft"): return f'<path d="{d}" transform="translate(0 {dy})" fill="{color}" opacity="{op}" filter="url(#{f})"/>'

tile, cog = squircle(412), soft_cog(C, 500, 268, 27, 10)
tache = ("M512 636 C548 588 622 584 668 624 C706 656 752 652 786 616 C796 606 810 614 808 630 "
         "C798 724 714 772 632 756 C580 746 536 720 512 684 C488 720 444 746 392 756 C310 772 226 724 216 630 "
         "C214 614 228 606 238 616 C272 652 318 656 356 624 C402 584 476 588 512 636Z")
def scale(d, k, cx, cy, dy=0):
    n = [float(v) for v in re.findall(r"-?[\d.]+", d)]; it = iter(range(len(n)))
    return re.sub(r"-?[\d.]+", lambda m: (lambda i: f"{(cx+(n[i]-cx)*k) if i%2==0 else (cy+(n[i]-cy)*k+dy):.1f}")(next(it)), d)
tache = scale(tache, .74, 512, 670, -22)
def lens(x, y, r):
    return (f'<circle cx="{x}" cy="{y}" r="{r}" fill="url(#face)"/>'
            f'<circle cx="{x-r*.30:.1f}" cy="{y-r*.34:.1f}" r="{r*.23:.1f}" fill="#fff" opacity="0.92"/>')

def lin(i, stops, x1=0, y1=0, x2=0, y2=1):
    return (f'<linearGradient id="{i}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">'
            + "".join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"/>' for o, c, a in stops) + '</linearGradient>')
def blur(i, s): return f'<filter id="{i}" x="-60%" y="-60%" width="220%" height="220%"><feGaussianBlur stdDeviation="{s}"/></filter>'
defs = "".join([
    f'<clipPath id="tile"><path d="{tile}"/></clipPath>', f'<clipPath id="around"><path clip-rule="evenodd" d="M0 0H{W}V{W}H0Z{cog}"/></clipPath>', f'<clipPath id="cog"><path d="{cog}"/></clipPath>',
    blur("soft", 20), blur("tight", 9),
    # straight diagonal, deep indigo at the lower left to amber at the upper right
    '<linearGradient id="sweep" gradientUnits="userSpaceOnUse" x1="220" y1="900" x2="804" y2="124">'
    + "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in (
        (0, "#2b1a8f"), (.38, "#7a2fd0"), (.72, "#f0527a"), (1, "#ffb35c")))
    + '</linearGradient>',
    lin("head", [(0, "#1a0f45", 0.62), (1, "#1a0f45", 0.5)], .2, 0, .7, 1),
    lin("face", [(0, "#fff0b8", 1), (1, "#ffc93c", 1)]),
    lin("edge", [(0, "#ffffff", .75), (.35, "#ffffff", .08), (.7, "#ffffff", 0), (1, "#ffffff", .35)], 0, 0, 1, 1)])
pathlib.Path(__file__).with_name("icon.svg").write_text(f'''<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{W}" viewBox="0 0 {W} {W}">
<defs>{defs}</defs>
<g clip-path="url(#tile)">
<rect width="{W}" height="{W}" fill="url(#sweep)"/>
<g clip-path="url(#around)">{shadow(cog, 26, "#1c0a50", .42)}</g>
<path d="{cog}" fill="url(#head)"/>
<g clip-path="url(#cog)"><path d="{cog}" fill="none" stroke="url(#edge)" stroke-width="10"/></g>
<g clip-path="url(#cog)">{shadow(tache, 20, "#0a0420", .45)}</g>
{lens(414, 462, 80)}{lens(616, 466, 64)}
{shadow(tache, 10, "#0a0420", .28, "tight")}
<path d="{tache}" fill="url(#face)"/>
<path d="{tile}" fill="none" stroke="url(#edge)" stroke-width="14"/>
</g>
</svg>
''')
