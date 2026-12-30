"""Check the colour pairs of docs/design/tokens.json against WCAG 2.2.

Text pairs need 4.5:1 (success criterion 1.4.3), user interface parts and
states need 3:1 (1.4.11). Each pair is checked in the light and dark theme
for every accent source, and in the contrast theme with two samples of
Windows contrast themes. Exit code 1 when any pair fails.

Usage: python check_contrast.py [--quiet]
Python standard library only.
"""

import sys

from build_tokens import load, resolve, resolve_contrast

NEED = {"text": 4.5, "ui": 3.0}


def rgba(value):
    h = value.lstrip("#")
    if len(h) not in (6, 8):
        raise ValueError("not a hex colour: " + value)
    a = int(h[6:8], 16) / 255 if len(h) == 8 else 1.0
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4)) + (a,)


def over(top, bottom):
    """Composite a colour with alpha over an opaque colour."""
    a = top[3]
    return tuple(round(top[i] * a + bottom[i] * (1 - a)) for i in range(3)) + (1.0,)


def luminance(c):
    def channel(v):
        v /= 255
        return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    r, g, b = (channel(v) for v in c[:3])
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def ratio(a, b):
    la, lb = sorted((luminance(a), luminance(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


def flatten(layers):
    """Composite a list of layers given top first; the last one must be opaque."""
    base = layers[-1]
    if base[3] < 1.0:
        raise ValueError("bottom layer has alpha")
    for layer in reversed(layers[:-1]):
        base = over(layer, base)
    return base


def themes(tokens):
    """Yield (label, lookup) where lookup maps a token name to rgba."""
    for accent in tokens["accent"]:
        if accent == "contrast":
            continue
        for theme in ("light", "dark"):
            yield f"{theme}/{accent}", (lambda n, t=theme, a=accent: rgba(resolve(tokens, n, t, a)))
    for sample, palette in tokens["system_colors"]["samples"].items():
        def lookup(n, p=palette):
            v = resolve_contrast(tokens, n)
            return rgba(v if v.startswith("#") else p[v])
        yield sample, lookup


def pair_value(lookup, check):
    bg = flatten([lookup(n) for n in check["bg"]])
    fg = lookup(check["fg"])
    if fg[3] < 1.0:
        fg = over(fg, bg)
    return ratio(fg, bg)



def main(argv):
    quiet = "--quiet" in argv
    tokens = load()
    checks = tokens["checks"]
    total = failed = 0
    worst = {}
    for label, lookup in themes(tokens):
        for kind in ("text", "ui"):
            for check in checks[kind]:
                value = pair_value(lookup, check)
                total += 1
                ok = value >= NEED[kind]
                key = (kind, label)
                if key not in worst or value < worst[key][0]:
                    worst[key] = (value, check)
                if not ok:
                    failed += 1
                if not ok or not quiet:
                    status = "PASS" if ok else "FAIL"
                    print(f"{status} {label:22} {kind:4} {value:5.2f}:1 (need {NEED[kind]}) "
                          f"{check['fg']} on {' over '.join(check['bg'])} - {check['use']}")
    print()
    print("Lowest ratio per theme:")
    for (kind, label), (value, check) in sorted(worst.items(), key=lambda kv: (kv[0][1], kv[0][0])):
        print(f"  {label:22} {kind:4} {value:5.2f}:1  {check['fg']} on {' over '.join(check['bg'])}")
    print()
    for item in checks["exempt"]:
        print(f"SKIP {item['fg']} - {item['use']}")
    print()
    print(f"{total - failed} of {total} pairs pass, {failed} fail")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
