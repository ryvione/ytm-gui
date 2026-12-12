
use egui::Color32;

pub fn from_rgb(px: &[[u8; 3]]) -> Option<Color32> {
    let mut buckets = [(0.0f64, 0.0f64, 0.0f64, 0.0f64); 12];
    let mut grey = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for p in px {
        let (r, g, b) = (p[0] as f64 / 255.0, p[1] as f64 / 255.0, p[2] as f64 / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let sat = if max > 0.0 { (max - min) / max } else { 0.0 };
        if sat < 0.18 || max < 0.12 {
            grey.0 += r;
            grey.1 += g;
            grey.2 += b;
            grey.3 += 1.0;
            continue;
        }
        let d = max - min;
        let h = if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        } * 60.0;
        let w = sat * sat * max;
        let i = ((h / 30.0) as usize).min(11);
        buckets[i].0 += r * w;
        buckets[i].1 += g * w;
        buckets[i].2 += b * w;
        buckets[i].3 += w;
    }
    let best = buckets.iter().copied().max_by(|a, b| a.3.total_cmp(&b.3))?;
    let (r, g, b) = if best.3 > 0.5 {
        (best.0 / best.3, best.1 / best.3, best.2 / best.3)
    } else if grey.3 > 0.0 {
        (grey.0 / grey.3, grey.1 / grey.3, grey.2 / grey.3)
    } else {
        return None;
    };
    let max = r.max(g).max(b).max(1e-6);
    let k = (0.62 / max).min(2.5);
    let c = |x: f64| ((x * k).clamp(0.0, 0.75) * 255.0) as u8;
    Some(Color32::from_rgb(c(r), c(g), c(b)))
}

pub async fn fetch(url: String) -> Option<Color32> {
    let bytes = reqwest::get(crate::model::sized(&url, 64)).await.ok()?.bytes().await.ok()?;
    let img = image::load_from_memory(&bytes).ok()?.thumbnail(32, 32).to_rgb8();
    let px: Vec<[u8; 3]> = img.pixels().map(|p| p.0).collect();
    from_rgb(&px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_vivid_colour() {
        let mut px = vec![[20u8, 20, 20]; 80];
        px.extend(vec![[200u8, 30, 40]; 20]);
        let c = from_rgb(&px).unwrap();
        assert!(c.r() > c.g() * 2 && c.r() > c.b() * 2, "{c:?}");
    }

    #[test]
    fn grey_art_gives_grey() {
        let c = from_rgb(&vec![[120u8, 120, 120]; 50]).unwrap();
        assert!(c.r().abs_diff(c.g()) < 4 && c.g().abs_diff(c.b()) < 4);
    }
}
