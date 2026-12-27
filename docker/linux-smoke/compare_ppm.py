"""Compares two binary PPM (P6) snapshots and prints how far they differ.

Exits non-zero when the sizes differ, or when more than MAX_FRACTION of the pixels differ by more
than TOLERANCE in any channel. Both limits are printed with the measured values.
"""

import sys

TOLERANCE = 2  # per channel, out of 255
MAX_FRACTION = 0.001


def read_ppm(path):
    with open(path, "rb") as f:
        data = f.read()
    fields = []
    i = 0
    while len(fields) < 4:
        while data[i:i + 1].isspace():
            i += 1
        j = i
        while not data[j:j + 1].isspace():
            j += 1
        fields.append(data[i:j])
        i = j
    i += 1  # the single whitespace after the header
    if fields[0] != b"P6" or fields[3] != b"255":
        raise SystemExit(f"{path}: not an 8-bit P6 file")
    return int(fields[1]), int(fields[2]), data[i:]


def main():
    (wa, ha, a), (wb, hb, b) = read_ppm(sys.argv[1]), read_ppm(sys.argv[2])
    print(f"reference {wa}x{ha}, candidate {wb}x{hb}")
    if (wa, ha) != (wb, hb):
        raise SystemExit("sizes differ")
    pixels = wa * ha
    differing = 0
    worst = 0
    for p in range(pixels):
        d = max(abs(a[3 * p + c] - b[3 * p + c]) for c in range(3))
        worst = max(worst, d)
        if d > TOLERANCE:
            differing += 1
    fraction = differing / pixels
    print(f"worst channel difference {worst}; {differing} of {pixels} pixels "
          f"({fraction:.5%}) differ by more than {TOLERANCE}; allowed {MAX_FRACTION:.3%}")
    sys.exit(0 if fraction <= MAX_FRACTION else 1)


main()
