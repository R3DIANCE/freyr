//! Freyr's tray icon, rasterized in code so no image decoder is needed:
//! the app logo (dark rounded tile, accent envelope), plus an unread dot when needed.

pub const SIZE: u32 = 32;

const TILE: [u8; 3] = [0x19, 0x1c, 0x20];
const EDGE: [u8; 3] = [0x30, 0x34, 0x3a];
const ACCENT: [u8; 3] = [0x74, 0xad, 0xe8];
const BADGE: [u8; 3] = [0xe5, 0x48, 0x4d];

/// Signed distance to a rounded rectangle centred at (cx, cy).
fn rounded_rect(x: f32, y: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (x - cx).abs() - (hw - r);
    let qy = (y - cy).abs() - (hh - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// Distance to the segment a-b.
fn segment(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (px, py) = (x - a.0, y - a.1);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((px - dx * t).powi(2) + (py - dy * t).powi(2)).sqrt()
}

fn coverage(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

/// RGBA pixels, `SIZE` x `SIZE`.
pub fn rgba(unread: bool) -> Vec<u8> {
    let s = SIZE as f32;
    let mut out = vec![0u8; (SIZE * SIZE * 4) as usize];
    for py in 0..SIZE {
        for px in 0..SIZE {
            let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
            // Background tile.
            let tile = rounded_rect(x, y, s / 2.0, s / 2.0, s / 2.0 - 1.0, s / 2.0 - 1.0, 7.0);
            let bg = coverage(tile);
            // 1 px lighter edge just inside the tile, as in the logo.
            let edge = coverage((tile + 0.5).abs() - 0.5);
            // Envelope: outline plus the flap.
            let body = rounded_rect(x, y, s / 2.0, s / 2.0 + 0.5, 9.5, 7.0, 1.5).abs() - 1.0;
            let flap = segment(x, y, (7.5, 11.0), (16.0, 17.5)).min(segment(x, y, (24.5, 11.0), (16.0, 17.5))) - 1.0;
            let ink = coverage(body.min(flap));
            let mut rgb = [0.0f32; 3];
            for i in 0..3 {
                let base = TILE[i] as f32 * (1.0 - edge) + EDGE[i] as f32 * edge;
                rgb[i] = base * (1.0 - ink) + ACCENT[i] as f32 * ink;
            }
            let mut alpha = bg;
            if unread {
                // Badge with a ring that cuts into the tile.
                let d = ((x - 25.5).powi(2) + (y - 6.5).powi(2)).sqrt();
                let ring = coverage(d - 6.5);
                let dot = coverage(d - 5.0);
                alpha = alpha * (1.0 - ring) + dot;
                for (c, b) in rgb.iter_mut().zip(BADGE) {
                    *c = *c * (1.0 - dot) + b as f32 * dot;
                }
            }
            let i = ((py * SIZE + px) * 4) as usize;
            out[i] = rgb[0] as u8;
            out[i + 1] = rgb[1] as u8;
            out[i + 2] = rgb[2] as u8;
            out[i + 3] = (alpha.clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(img: &[u8], x: u32, y: u32) -> [u8; 4] {
        let i = ((y * SIZE + x) * 4) as usize;
        [img[i], img[i + 1], img[i + 2], img[i + 3]]
    }

    #[test]
    fn draws_the_logo() {
        let img = rgba(false);
        let badged = rgba(true);
        if let Ok(path) = std::env::var("FREYR_DUMP_ICON") {
            std::fs::write(format!("{path}-plain.rgba"), &img).unwrap();
            std::fs::write(format!("{path}-unread.rgba"), &badged).unwrap();
        }
        assert_eq!(px(&img, 0, 0)[3], 0, "rounded corner is transparent");
        assert_eq!(px(&img, 16, 26), [TILE[0], TILE[1], TILE[2], 255], "dark tile below the envelope");
        let side = px(&img, 6, 16);
        assert!(side[2] > 200 && side[3] == 255, "envelope side is accent: {side:?}");
        assert!(px(&badged, 25, 6)[0] > 200, "unread dot is red");
    }
}
