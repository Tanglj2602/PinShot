use pinshot_core::geom::{Point, Rect};

/// A drag arrives at pixel *centres*; the raster crop uses half-open bounds.
/// Quantize each endpoint independently, then clip to the capture.
pub(crate) fn drag_crop(a: Point, b: Point, bounds: Rect) -> Option<Rect> {
    if ![a.x, a.y, b.x, b.y].iter().all(|v| v.is_finite()) {
        return None;
    }
    let x = a.x.min(b.x).floor();
    let y = a.y.min(b.y).floor();
    let right = a.x.max(b.x).floor() + 1.0;
    let bottom = a.y.max(b.y).floor() + 1.0;
    let rect = Rect::from_xyxy(x, y, right, bottom).intersect(bounds);
    rect.is_valid_sel().then_some(rect)
}

/// Input candidates were enumerated in z-order before the GPUI window opened.
pub(crate) fn hover_rect(windows: &[Rect], p: Point, bounds: Rect) -> Option<Rect> {
    windows.iter().copied().find_map(|window| {
        let local = window.intersect(bounds);
        (local.contains(p) && local.is_valid_sel()).then_some(local)
    })
}

/// Extract only the chosen rectangle from GPUI's retained BGRA texture source.
pub(crate) fn crop_bgra(
    width: u32,
    height: u32,
    bytes: &[u8],
    rect: Rect,
) -> Option<pinshot_core::raster::Raster> {
    let stride = (width as usize).checked_mul(4)?;
    if bytes.len() != stride.checked_mul(height as usize)? {
        return None;
    }
    let (x, y, w, h) = rect
        .intersect(Rect::new(0., 0., width as f32, height as f32))
        .to_i32();
    if x < 0 || y < 0 || w < 1 || h < 1 {
        return None;
    }
    let row_len = (w as usize).checked_mul(4)?;
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(row_len.checked_mul(h as usize)?)
        .ok()?;
    for row in y as usize..(y as usize).checked_add(h as usize)? {
        let start = row
            .checked_mul(stride)?
            .checked_add((x as usize).checked_mul(4)?)?;
        for px in bytes
            .get(start..start.checked_add(row_len)?)?
            .chunks_exact(4)
        {
            rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
    }
    pinshot_core::raster::Raster::from_rgba(w as u32, h as u32, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_reverse_drag_does_not_grab_an_extra_row_or_column() {
        let bounds = Rect::new(0., 0., 30., 30.);
        for (a, b) in [
            (Point::new(7.1, 2.1), Point::new(12.9, 16.9)),
            (Point::new(12.9, 16.9), Point::new(7.1, 2.1)),
        ] {
            assert_eq!(drag_crop(a, b, bounds), Some(Rect::new(7., 2., 6., 15.)));
        }
    }

    #[test]
    fn negative_origin_window_keeps_exact_physical_crop() {
        let bounds = Rect::new(0., 0., 3840., 1200.);
        let physical = Rect::new(-1800., 100., 200., 120.);
        let rect = physical.translated(1920., 0.);
        let hit = hover_rect(&[rect], Point::new(121., 102.), bounds).unwrap();
        assert_eq!(hit, Rect::new(120., 100., 200., 120.));
        assert_eq!(
            drag_crop(
                hit.top_left(),
                Point::new(hit.right() - 1., hit.bottom() - 1.),
                bounds
            ),
            Some(hit)
        );
    }

    #[test]
    fn hover_uses_topmost_usable_window_and_clips_outside_desktop() {
        let bounds = Rect::new(0., 0., 100., 100.);
        let windows = [Rect::new(-10., 0., 20., 50.), Rect::new(0., 0., 100., 100.)];
        assert_eq!(
            hover_rect(&windows, Point::new(4., 20.), bounds),
            Some(Rect::new(0., 0., 10., 50.))
        );
        assert_eq!(
            hover_rect(&windows, Point::new(40., 20.), bounds),
            Some(bounds)
        );
        assert!(drag_crop(Point::new(f32::NAN, 0.), Point::new(9., 9.), bounds).is_none());
    }
    #[test]
    fn cropped_pixels_keep_channel_order_and_reject_a_short_buffer() {
        let bytes: Vec<_> = (0..16).flat_map(|n| [180, 5, n, 255]).collect();
        let rect = Rect::new(1., 1., 2., 2.);
        let out = crop_bgra(4, 4, &bytes, rect).unwrap();
        assert_eq!(
            out.pixels,
            [
                5, 5, 180, 255, 6, 5, 180, 255, 9, 5, 180, 255, 10, 5, 180, 255
            ]
        );
        assert!(crop_bgra(4, 4, &bytes[..bytes.len() - 1], rect).is_none());
    }
}
