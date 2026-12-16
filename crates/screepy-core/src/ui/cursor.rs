pub type Polygon = Vec<(f64, f64)>;

pub const REACH: f64 = 20.0;

const ARROW: [(f64, f64); 10] = [
    (-10.0, 0.0),
    (-4.0, -5.0),
    (-4.0, -1.5),
    (4.0, -1.5),
    (4.0, -5.0),
    (10.0, 0.0),
    (4.0, 5.0),
    (4.0, 1.5),
    (-4.0, 1.5),
    (-4.0, 5.0),
];

const POINTER: [(f64, f64); 7] = [
    (0.0, 0.0),
    (0.0, 16.0),
    (4.0, 12.5),
    (7.0, 18.5),
    (9.5, 17.3),
    (6.6, 11.5),
    (11.5, 11.5),
];

fn bar(x: f64, y: f64, w: f64, h: f64) -> Polygon {
    vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
}

fn turned(shape: &[(f64, f64)], degrees: f64) -> Polygon {
    let (sin, cos) = degrees.to_radians().sin_cos();
    shape
        .iter()
        .map(|(x, y)| (x * cos - y * sin, x * sin + y * cos))
        .collect()
}

pub fn shape(name: &str) -> Vec<Polygon> {
    match name {
        "e-resize" | "w-resize" | "ew-resize" => vec![turned(&ARROW, 0.0)],
        "n-resize" | "s-resize" | "ns-resize" => vec![turned(&ARROW, 90.0)],
        "nw-resize" | "se-resize" | "nwse-resize" => vec![turned(&ARROW, 45.0)],
        "ne-resize" | "sw-resize" | "nesw-resize" => vec![turned(&ARROW, -45.0)],
        "move" => vec![turned(&ARROW, 0.0), turned(&ARROW, 90.0)],
        "default" | "pointer" => vec![POINTER.to_vec()],
        "text" => vec![
            bar(-0.75, -9.0, 1.5, 18.0),
            bar(-3.5, -9.75, 7.0, 1.5),
            bar(-3.5, 8.25, 7.0, 1.5),
        ],
        _ => vec![
            bar(-11.0, -0.75, 8.0, 1.5),
            bar(3.0, -0.75, 8.0, 1.5),
            bar(-0.75, -11.0, 1.5, 8.0),
            bar(-0.75, 3.0, 1.5, 8.0),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Handle;

    const NAMES: [&str; 12] = [
        "crosshair",
        "default",
        "pointer",
        "text",
        "move",
        "n-resize",
        "s-resize",
        "e-resize",
        "w-resize",
        "ne-resize",
        "nw-resize",
        "se-resize",
    ];

    #[test]
    fn every_cursor_fits_around_the_hot_spot() {
        for name in NAMES {
            let polygons = shape(name);
            assert!(!polygons.is_empty(), "{name}");
            for polygon in polygons {
                assert!(polygon.len() >= 3, "{name}");
                for (x, y) in polygon {
                    assert!(x.abs() <= REACH && y.abs() <= REACH, "{name}: {x}, {y}");
                }
            }
        }
    }

    #[test]
    fn handles_get_an_arrow_along_their_axis() {
        for handle in Handle::KNOBS {
            assert_eq!(shape(handle.cursor()).len(), 1, "{}", handle.cursor());
        }
        let tip = |name: &str| shape(name)[0][5];
        let (x, y) = tip("e-resize");
        assert!((x - 10.0).abs() < 1e-9 && y.abs() < 1e-9);
        let (x, y) = tip("s-resize");
        assert!(x.abs() < 1e-9 && (y - 10.0).abs() < 1e-9);
        let (x, y) = tip("se-resize");
        assert!(x > 7.0 && y > 7.0);
        let (x, y) = tip("ne-resize");
        assert!(x > 7.0 && y < -7.0);
        assert_eq!(shape("move").len(), 2);
    }

    #[test]
    fn unknown_names_fall_back_to_the_crosshair() {
        assert_eq!(shape("nonsense"), shape("crosshair"));
        assert_eq!(shape("crosshair").len(), 4);
    }
}
