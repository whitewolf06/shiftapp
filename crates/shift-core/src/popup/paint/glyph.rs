//! Centered 16-unit outline glyphs, independent of symbol-font installation.
use super::raster::Canvas;

pub(super) enum Glyph {
    More,
    Close,
    Case,
    Pad,
    Cpu,
    Memory,
    Disk,
    Pulse,
    Monitor,
    Folders,
    Clock,
    Cup,
    Back,
    Chevron,
    Open,
    Power,
}

pub(super) fn icon(c: &mut Canvas, glyph: Glyph, center: [f32; 2], ink: u32) {
    use Glyph::*;
    let [cx, cy] = center;
    let x = cx - 8.;
    let y = cy - 8.;
    let stroke = |c: &mut Canvas, points: &[(f32, f32)]| {
        for pair in points.windows(2) {
            let abs = |(u, v): (f32, f32)| (x + u, y + v);
            c.line([abs(pair[0]), abs(pair[1])], 1.28, ink);
        }
    };
    let outline = |c: &mut Canvas, bounds: [f32; 4], radius: f32| {
        let [u, v, w, h] = bounds;
        let (mx, my) = (x + u + w / 2., y + v + h / 2.);
        c.shape(
            [x + u - 1., y + v - 1., x + u + w + 1., y + v + h + 1.],
            ink,
            |px, py| {
                let a = (px - mx).abs() - w / 2. + radius;
                let b = (py - my).abs() - h / 2. + radius;
                let edge = if a > 0. && b > 0. {
                    (a * a + b * b).sqrt()
                } else {
                    a.max(b)
                };
                (edge - radius).abs() - 0.62
            },
        )
    };
    let dot = |c: &mut Canvas, a: f32, b: f32, size: f32| {
        c.rect(
            [x + a - size / 2., y + b - size / 2., size, size],
            size / 2.,
            ink,
        );
    };
    match glyph {
        Disk => {
            outline(c, [1., 8., 14., 6.], 1.6);
            stroke(c, &[(1., 9.), (3.5, 2.5), (12.5, 2.5), (15., 9.)]);
            dot(c, 4., 11., 1.6);
            dot(c, 7., 11., 1.6);
        }
        Pulse => stroke(
            c,
            &[
                (0.5, 8.),
                (4., 8.),
                (6., 2.),
                (9.5, 14.),
                (12., 8.),
                (15.5, 8.),
            ],
        ),
        More => {
            for a in [2.5, 8., 13.5] {
                dot(c, a, 8., 2.5)
            }
        }
        Close => {
            stroke(c, &[(4., 4.), (12., 12.)]);
            stroke(c, &[(4., 12.), (12., 4.)]);
        }
        Case => {
            outline(c, [0.5, 4., 15., 10.5], 1.7);
            stroke(
                c,
                &[
                    (5., 4.),
                    (5., 2.),
                    (6., 1.),
                    (10., 1.),
                    (11., 2.),
                    (11., 4.),
                ],
            );
            stroke(c, &[(0.5, 7.5), (5., 9.), (11., 9.), (15.5, 7.5)]);
            stroke(c, &[(8., 8.5), (8., 10.)]);
        }
        Pad => {
            stroke(
                c,
                &[
                    (3., 2.5),
                    (13., 2.5),
                    (15., 3.5),
                    (16., 6.),
                    (16.8, 11.8),
                    (16.1, 13.5),
                    (14., 13.8),
                    (11., 10.8),
                    (5., 10.8),
                    (2., 13.8),
                    (-0.1, 13.5),
                    (-0.8, 11.8),
                    (0., 6.),
                    (1., 3.5),
                    (3., 2.5),
                ],
            );
            stroke(c, &[(2.5, 6.8), (5.5, 6.8)]);
            stroke(c, &[(4., 5.3), (4., 8.3)]);
            dot(c, 11., 7.7, 1.7);
            dot(c, 13., 5.7, 1.7);
        }
        Cpu => {
            outline(c, [3., 3., 10., 10.], 1.8);
            outline(c, [5.8, 5.8, 4.4, 4.4], 0.7);
            for p in [5.5, 8., 10.5] {
                stroke(c, &[(p, 1.5), (p, 3.)]);
                stroke(c, &[(p, 13.), (p, 14.5)]);
                stroke(c, &[(1.5, p), (3., p)]);
                stroke(c, &[(13., p), (14.5, p)]);
            }
        }
        Memory => {
            outline(c, [1.5, 4., 13., 7.], 1.);
            for a in [4.5, 8., 11.5] {
                stroke(c, &[(a, 6.5), (a, 8.5)]);
                stroke(c, &[(a, 11.), (a, 13.)]);
            }
        }
        Monitor => {
            outline(c, [1., 1.5, 14., 10.5], 1.4);
            stroke(c, &[(8., 12.), (8., 14.7)]);
            stroke(c, &[(4.8, 14.7), (11.2, 14.7)]);
        }
        Folders => {
            stroke(
                c,
                &[
                    (4., 10.),
                    (4., 2.7),
                    (5., 1.7),
                    (8., 1.7),
                    (10., 3.5),
                    (14., 3.5),
                    (15., 4.5),
                    (15., 10.),
                    (14., 11.),
                    (5., 11.),
                    (4., 10.),
                ],
            );
            stroke(c, &[(1., 5.), (1., 13.), (2., 14.), (11., 14.)]);
        }
        Cup => {
            stroke(
                c,
                &[
                    (1., 6.),
                    (12., 6.),
                    (12., 12.),
                    (10., 14.),
                    (3., 14.),
                    (1., 12.),
                    (1., 6.),
                ],
            );
            stroke(
                c,
                &[
                    (12., 6.),
                    (14., 6.),
                    (15., 7.),
                    (15., 9.),
                    (14., 10.),
                    (12., 10.),
                ],
            );
            for u in [3., 6.5, 10.] {
                stroke(c, &[(u, 1.), (u, 3.)]);
            }
        }
        Back => stroke(c, &[(10., 3.), (5., 8.), (10., 13.)]),
        Clock => {
            outline(c, [1., 1., 14., 14.], 7.);
            stroke(c, &[(8., 4.), (8., 8.), (10.6, 9.5)]);
        }
        Chevron => stroke(c, &[(6., 4.), (10., 8.), (6., 12.)]),
        Open => {
            stroke(c, &[(4., 12.), (12., 4.)]);
            stroke(c, &[(4., 4.), (12., 4.), (12., 12.)]);
        }
        Power => {
            let arc: Vec<_> = (0..=18)
                .map(|i| {
                    let angle = 0.69 + i as f32 * 0.2724;
                    (8. + angle.sin() * 6., 8.6 - angle.cos() * 6.)
                })
                .collect();
            stroke(c, &arc);
            stroke(c, &[(8., 1.), (8., 7.)]);
        }
    }
}

// Two mirrored bands from the ShiftApp mark in the approved prototype.
pub(super) fn logo(c: &mut Canvas, mode: u32, tail: u32) {
    let polygon = [
        (2., 16.),
        (13., 3.),
        (16., 2.),
        (27., 2.),
        (18., 12.),
        (14., 12.),
        (5., 22.),
    ];
    let unit = 25. / 32.;
    for (reverse, color) in [(false, mode), (true, tail)] {
        c.shape([19., 20., 44., 45.], color, |x, y| {
            let (u, v) = ((x - 19.) / unit, (y - 20.) / unit);
            let (u, v) = if reverse { (32. - u, 32. - v) } else { (u, v) };
            let mut distance: f32 = 4096.;
            let mut inside = false;
            let mut last = polygon[polygon.len() - 1];
            for &(a, b) in &polygon {
                let (dx, dy) = (last.0 - a, last.1 - b);
                if (b > v) != (last.1 > v) && u < a + (v - b) * dx / dy {
                    inside = !inside;
                }
                let t = (((u - a) * dx + (v - b) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
                let (rx, ry) = (u - a - t * dx, v - b - t * dy);
                distance = distance.min(rx * rx + ry * ry);
                last = (a, b);
            }
            distance.sqrt() * unit * if inside { -1. } else { 1. }
        })
    }
}
