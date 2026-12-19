//! PinShot's own 24-unit toolbar glyphs. Rasterize at 2× for crisp scaled UI.
use pinshot_core::{annotation::Tool, raster::Raster};
use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

pub(crate) fn glyph(tool: Tool, color: [u8; 3]) -> Raster {
    let mut pixmap = Pixmap::new(48, 48).expect("fixed icon size");
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], 255);
    paint.anti_alias = true;
    let stroke = Stroke {
        width: 1.65,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    let mut path = PathBuilder::new();
    let mut line = |points: &[(f32, f32)], close: bool| {
        if let Some(((x, y), tail)) = points.split_first() {
            path.move_to(*x, *y);
            for (x, y) in tail {
                path.line_to(*x, *y);
            }
            if close {
                path.close();
            }
        }
    };
    match tool {
        Tool::Select => line(
            &[
                (5., 3.),
                (5., 19.),
                (9.4, 14.6),
                (13., 21.),
                (16., 19.4),
                (12.4, 13.2),
                (19., 13.2),
            ],
            true,
        ),
        Tool::Rect => path.push_rect(tiny_skia::Rect::from_ltrb(3.7, 5.8, 20.3, 18.2).unwrap()),
        Tool::Ellipse => path.push_oval(tiny_skia::Rect::from_ltrb(3.7, 5.3, 20.3, 18.7).unwrap()),
        Tool::Line => {
            line(&[(5., 19.), (19., 5.)], false);
            line(&[(3.8, 19.), (5., 20.2), (6.2, 19.), (5., 17.8)], true);
            line(&[(17.8, 5.), (19., 6.2), (20.2, 5.), (19., 3.8)], true);
        }
        Tool::Pen => {
            line(
                &[(4., 19.8), (5., 15.4), (16.6, 3.8), (20.2, 7.4), (8.6, 19.)],
                true,
            );
            line(&[(13.9, 6.5), (17.5, 10.1)], false);
        }
        Tool::Marker => {
            line(
                &[
                    (3.8, 15.8),
                    (5.6, 20.2),
                    (9.9, 18.4),
                    (19.8, 8.5),
                    (15.5, 4.2),
                ],
                true,
            );
            line(&[(5.6, 20.2), (20.2, 20.2)], false);
        }
        Tool::Mosaic => {
            path.push_rect(tiny_skia::Rect::from_ltrb(4., 4., 20., 20.).unwrap());
            path.move_to(12., 4.);
            path.line_to(12., 20.);
            path.move_to(4., 12.);
            path.line_to(20., 12.);
            path.push_rect(tiny_skia::Rect::from_ltrb(6.4, 6.4, 9.6, 9.6).unwrap());
            path.push_rect(tiny_skia::Rect::from_ltrb(14.4, 14.4, 17.6, 17.6).unwrap());
        }
        Tool::Text => {
            line(&[(4.8, 7.5), (4.8, 5.4), (19.2, 5.4), (19.2, 7.5)], false);
            line(&[(12., 5.4), (12., 18.8)], false);
            line(&[(8.5, 18.8), (15.5, 18.8)], false);
        }
        Tool::Number => {
            line(&[(9.1, 10.1), (12.3, 7.8), (12.3, 16.)], false);
            line(&[(9.6, 16.), (15., 16.)], false);
            path.push_circle(12., 12., 8.2);
        }
        Tool::Eraser => {
            line(
                &[
                    (3.9, 14.9),
                    (13.9, 4.9),
                    (20., 11.),
                    (12.3, 18.7),
                    (7.7, 18.7),
                ],
                true,
            );
            line(&[(9.5, 9.3), (15.6, 15.4)], false);
            line(&[(12.3, 18.7), (20.4, 18.7)], false);
        }
    }
    if let Some(path) = path.finish() {
        pixmap.stroke_path(
            &path,
            &paint,
            &stroke,
            Transform::from_scale(2.0, 2.0),
            None,
        );
    }
    let mut pixels = Vec::with_capacity(48 * 48 * 4);
    for p in pixmap.pixels() {
        let c = p.demultiply();
        pixels.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Raster::from_rgba(48, 48, pixels).expect("fixed icon dimensions")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_glyphs_are_bounded_visible_and_use_the_requested_theme_ink() {
        for tool in std::iter::once(Tool::Select).chain(Tool::DRAW) {
            let color = [160, 201, 255];
            let image = glyph(tool, color);
            assert_eq!((image.width, image.height), (48, 48));
            assert!(
                image
                    .pixels
                    .chunks_exact(4)
                    .any(|p| p == [160, 201, 255, 255])
            );
            for i in 0..48 {
                assert_eq!(image.pixels[(i * 48 * 4) + 3], 0);
                assert_eq!(image.pixels[((47 * 48 + i) * 4) + 3], 0);
            }
        }
    }
}
