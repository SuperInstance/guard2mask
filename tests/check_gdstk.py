"""Open the files from `examples/write_gdsii.rs` with gdstk, a GDSII reader
that shares nothing with this crate, and compare every polygon.

Usage: pip install gdstk
       cargo run --example write_gdsii -- DIR
       python tests/check_gdstk.py DIR
"""

import pathlib
import sys

import gdstk


def square(layer, x, y):
    """A 0.5 um square with its lower left corner at (x, y) um."""
    corners = [(x, y), (x + 0.5, y), (x + 0.5, y + 0.5), (x, y + 0.5)]
    return (layer, 0, tuple(sorted((round(a, 6), round(b, 6)) for a, b in corners)))


# Written out by hand from the layout rules: variables in name order, layers
# 1, 2, 3 in turn, 1 um apart going up, 11 to a column, columns 3 um apart,
# and shifted by -0.5, 0 or +0.5 um for Neg, Zero and Pos.
EXPECTED = {
    "three.gds": [square(1, -0.5, 0.0), square(2, 0.0, 1.0), square(3, 0.5, 2.0)],
    "grid.gds": [
        square(i % 3 + 1, 3.0 * (i // 11) + 0.5 * (i % 3 - 1), 1.0 * (i % 11))
        for i in range(14)
    ],
}


def main(directory):
    for name, expected in EXPECTED.items():
        lib = gdstk.read_gds(str(pathlib.Path(directory) / name))
        assert abs(lib.unit - 1e-6) < 1e-18, f"user unit {lib.unit}"
        assert abs(lib.precision - 1e-9) < 1e-21, f"precision {lib.precision}"
        tops = lib.top_level()
        assert [cell.name for cell in tops] == ["TOP"], tops
        found = sorted(
            (p.layer, p.datatype, tuple(sorted((round(x, 6), round(y, 6)) for x, y in p.points)))
            for p in tops[0].get_polygons()
        )
        assert found == sorted(expected), f"{name}:\n{found}\nexpected\n{sorted(expected)}"
        print(f"{name}: {len(found)} polygons match")


if __name__ == "__main__":
    main(sys.argv[1])
