use std::sync::OnceLock;

use rune::TrayIcon;

// Leave room for the pulse around the 27 px mark.
pub const ICON_SIZE: u32 = 40;
pub const PULSE_FRAMES: usize = 24;
const MARK_SPAN: f32 = 27.0;
const VIEW: f32 = 24.0;
const SUPERSAMPLE: u32 = 4;

const P1: [(f32, f32); 6] = [
    (1.0, 1.0),
    (20.0, 1.0),
    (15.0, 6.0),
    (6.0, 6.0),
    (6.0, 15.0),
    (1.0, 20.0),
];
const P2: [(f32, f32); 6] = [
    (23.0, 23.0),
    (4.0, 23.0),
    (9.0, 18.0),
    (18.0, 18.0),
    (18.0, 9.0),
    (23.0, 4.0),
];

fn inside(x: f32, y: f32, poly: &[(f32, f32); 6]) -> bool {
    let mut hit = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            hit = !hit;
        }
        j = i;
    }
    hit
}

fn sd_rounded_square(px: f32, py: f32, half: f32, radius: f32) -> f32 {
    let qx = px.abs() - (half - radius);
    let qy = py.abs() - (half - radius);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - radius
}

pub const PAUSED_DIM: f32 = 0.42;

pub fn render(glyph_scale: f32, ring_scale: f32, ring_alpha: f32) -> TrayIcon {
    render_dimmed(glyph_scale, ring_scale, ring_alpha, 1.0)
}

// Windows uses the alpha channel as the tray icon mask.
pub fn render_dimmed(glyph_scale: f32, ring_scale: f32, ring_alpha: f32, dim: f32) -> TrayIcon {
    TrayIcon::rgba(
        ICON_SIZE,
        ICON_SIZE,
        render_pixels_dimmed(glyph_scale, ring_scale, ring_alpha, dim),
    )
    .template(true)
}

#[cfg(test)]
pub fn render_pixels(glyph_scale: f32, ring_scale: f32, ring_alpha: f32) -> Vec<u8> {
    render_pixels_dimmed(glyph_scale, ring_scale, ring_alpha, 1.0)
}

fn render_pixels_dimmed(glyph_scale: f32, ring_scale: f32, ring_alpha: f32, dim: f32) -> Vec<u8> {
    let dim = dim.clamp(0.0, 1.0);
    let size = ICON_SIZE;
    let half = size as f32 * 0.5;
    let unit = MARK_SPAN / VIEW;
    let glyph_scale = glyph_scale.max(0.1);
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / SUPERSAMPLE as f32;
    for y in 0..size {
        for x in 0..size {
            let mut cov1 = 0.0f32;
            let mut cov2 = 0.0f32;
            let mut ring = 0.0f32;
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let fx = x as f32 + (sx as f32 + 0.5) * inv;
                    let fy = y as f32 + (sy as f32 + 0.5) * inv;
                    let ux = 12.0 + (fx - half) / (unit * glyph_scale);
                    let uy = 12.0 + (fy - half) / (unit * glyph_scale);
                    if inside(ux, uy, &P1) {
                        cov1 += inv * inv;
                    }
                    if inside(ux, uy, &P2) {
                        cov2 += inv * inv;
                    }
                    if ring_alpha > 0.0 {
                        let box_half = (MARK_SPAN * 0.5) * ring_scale;
                        let d = sd_rounded_square(fx - half, fy - half, box_half, box_half * 0.24);
                        if d.abs() <= 0.9 {
                            ring += inv * inv;
                        }
                    }
                }
            }
            let mark = cov1 + (1.0 - cov1) * cov2 * 0.62;
            let a = mark + (1.0 - mark) * ring * ring_alpha.clamp(0.0, 1.0);
            let alpha = (a.clamp(0.0, 1.0) * dim * 255.0).round() as u8;
            if alpha > 0 {
                let idx = ((y * size + x) * 4) as usize;
                pixels[idx] = 255;
                pixels[idx + 1] = 255;
                pixels[idx + 2] = 255;
                pixels[idx + 3] = alpha;
            }
        }
    }
    pixels
}

pub fn base() -> TrayIcon {
    static ICON: OnceLock<TrayIcon> = OnceLock::new();
    ICON.get_or_init(|| render(1.0, 0.0, 0.0)).clone()
}

pub fn paused() -> TrayIcon {
    static ICON: OnceLock<TrayIcon> = OnceLock::new();
    ICON.get_or_init(|| render_dimmed(1.0, 0.0, 0.0, PAUSED_DIM))
        .clone()
}

pub fn pulse_frame_index(k: f32) -> usize {
    let k = if k.is_nan() { 0.0 } else { k.clamp(0.0, 1.0) };
    (k * (PULSE_FRAMES - 1) as f32).round() as usize
}

pub fn pulse_frame(index: usize) -> TrayIcon {
    static FRAMES: OnceLock<Vec<TrayIcon>> = OnceLock::new();
    let frames = FRAMES.get_or_init(|| {
        (0..PULSE_FRAMES)
            .map(|i| frame(i as f32 / (PULSE_FRAMES - 1) as f32))
            .collect()
    });
    frames[index.min(PULSE_FRAMES - 1)].clone()
}

fn ease_out(k: f32) -> f32 {
    1.0 - (1.0 - k).powi(3)
}

fn ease_in_out(k: f32) -> f32 {
    if k < 0.5 {
        4.0 * k * k * k
    } else {
        1.0 - (-2.0 * k + 2.0).powi(3) / 2.0
    }
}

pub fn frame(k: f32) -> TrayIcon {
    let k = if k.is_nan() { 0.0 } else { k.clamp(0.0, 1.0) };
    let glyph = if k < 0.35 {
        1.0 + 0.14 * ease_out(k / 0.35)
    } else {
        1.14 - 0.14 * ease_in_out((k - 0.35) / 0.65)
    };
    let ring_k = (k / 0.78).clamp(0.0, 1.0);
    let ring_scale = 0.88 + 0.40 * ease_out(ring_k);
    let ring_alpha = 0.85 * (1.0 - ring_k);
    render(glyph, ring_scale, ring_alpha)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha_at(pixels: &[u8], x: u32, y: u32) -> u8 {
        pixels[((y * ICON_SIZE + x) * 4 + 3) as usize]
    }

    #[test]
    fn resting_icon_draws_two_halves_and_leaves_corners_transparent() {
        let px = render_pixels(1.0, 0.0, 0.0);
        assert_eq!(px.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
        assert_eq!(alpha_at(&px, 0, 0), 0);
        assert_eq!(alpha_at(&px, ICON_SIZE - 1, ICON_SIZE - 1), 0);
        // The 27 px mark is centered in a 40 px bitmap.
        let top_arm = alpha_at(&px, 18, 10);
        let bottom_arm = alpha_at(&px, 27, 27);
        assert!(top_arm > 240, "top arm alpha {top_arm}");
        assert!(
            (140..=175).contains(&bottom_arm),
            "bottom arm alpha {bottom_arm}"
        );
        assert_eq!(alpha_at(&px, 20, 20), 0);
    }

    #[test]
    fn mark_covers_center_and_not_the_corners() {
        assert!(inside(2.0, 2.0, &P1));
        assert!(!inside(2.0, 2.0, &P2));
        assert!(inside(22.0, 22.0, &P2));
        assert!(!inside(22.0, 22.0, &P1));
        assert!(!inside(12.0, 12.0, &P1));
        assert!(!inside(12.0, 12.0, &P2));
        assert!(!inside(19.0, 5.0, &P1));
        assert!(!inside(5.0, 19.0, &P1));
        assert!(!inside(5.0, 5.0, &P2));
    }

    #[test]
    fn ring_sits_outside_the_resting_mark() {
        let d_edge = sd_rounded_square(
            MARK_SPAN * 0.5,
            0.0,
            MARK_SPAN * 0.5,
            MARK_SPAN * 0.5 * 0.24,
        );
        assert!(d_edge.abs() < 0.01);
        let d_inside = sd_rounded_square(0.0, 0.0, MARK_SPAN * 0.5, MARK_SPAN * 0.5 * 0.24);
        assert!(d_inside < -5.0);
    }

    #[test]
    fn pulse_starts_at_rest_swells_and_returns() {
        let rest = render_pixels(1.0, 0.0, 0.0);
        let start = render_pixels(1.0, 0.88, 0.85);
        let peak = render_pixels(1.14, 1.08, 0.45);
        let end = render_pixels(1.0, 1.28, 0.0);
        assert_eq!(rest, end, "pulse ends on the resting frame");
        assert_ne!(rest, start, "ring is visible when the pulse starts");
        let lit = |px: &[u8]| px.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
        assert!(lit(&peak) > lit(&rest));
        let _ = (frame(0.0), frame(0.5), frame(1.0));
    }

    #[test]
    fn paused_icon_is_the_resting_mark_at_reduced_alpha() {
        let rest = render_pixels(1.0, 0.0, 0.0);
        let dim = render_pixels_dimmed(1.0, 0.0, 0.0, PAUSED_DIM);
        let top = alpha_at(&rest, 10, 6) as f32;
        let dim_top = alpha_at(&dim, 10, 6) as f32;
        assert!(
            (dim_top - top * PAUSED_DIM).abs() <= 1.5,
            "dimmed alpha {dim_top} vs {}",
            top * PAUSED_DIM
        );
        assert_eq!(alpha_at(&dim, 0, 0), 0);
        let _ = paused();
    }

    #[test]
    fn frame_clamps_progress() {
        assert_eq!(frame(-0.5), frame(0.0));
        assert_eq!(frame(1.5), frame(1.0));
        assert_eq!(frame(f32::NAN), frame(0.0));
        assert_eq!(pulse_frame_index(-1.0), 0);
        assert_eq!(pulse_frame_index(2.0), PULSE_FRAMES - 1);
        assert_eq!(pulse_frame_index(0.5), 12, "0.5 * 23 rounds to 12");
        let _ = pulse_frame(0);
        let _ = pulse_frame(1000);
    }

    #[test]
    fn zero_dim_is_transparent() {
        let px = render_pixels_dimmed(1.0, 1.08, 0.5, 0.0);
        assert!(px.iter().all(|&b| b == 0), "dim 0 leaves nothing visible");
        let px = render_pixels_dimmed(1.0, 0.88, 0.85, -1.0);
        assert!(px.iter().all(|&b| b == 0), "negative dim clamps to 0");
    }
}
