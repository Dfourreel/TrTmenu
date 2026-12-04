const BOLT: [(f32, f32); 6] = [
    (0.585, 0.050),
    (0.205, 0.560),
    (0.455, 0.560),
    (0.400, 0.950),
    (0.795, 0.420),
    (0.540, 0.420),
];
const SOFTNESS: f32 = 0.022;

fn bolt_distance(x: f32, y: f32) -> f32 {
    let mut nearest = f32::MAX;
    let mut inside = false;
    let mut j = BOLT.len() - 1;
    for i in 0..BOLT.len() {
        let (a, b) = (BOLT[i], BOLT[j]);
        let (ex, ey) = (b.0 - a.0, b.1 - a.1);
        let (px, py) = (x - a.0, y - a.1);
        let t = ((px * ex + py * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        nearest = nearest.min((px - ex * t).hypot(py - ey * t));
        if (a.1 > y) != (b.1 > y) && x < ex * (y - a.1) / ey + a.0 {
            inside = !inside;
        }
        j = i;
    }
    if inside {
        -nearest
    } else {
        nearest
    }
}

fn tile_distance(x: f32, y: f32, radius: f32) -> f32 {
    let qx = (x - 0.5).abs() - (0.5 - radius);
    let qy = (y - 0.5).abs() - (0.5 - radius);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

pub fn render(size: u32, top: [u8; 3], bottom: [u8; 3], ink: [u8; 3]) -> Vec<u8> {
    let pixel = 1.0 / size as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (x, y) = ((px as f32 + 0.5) * pixel, (py as f32 + 0.5) * pixel);
            let tile = (0.5 - tile_distance(x, y, 0.30) / pixel).clamp(0.0, 1.0);
            let (bx, by) = ((x - 0.5) / 0.74 + 0.5, (y - 0.5) / 0.74 + 0.5);
            let bolt = (0.5 - (bolt_distance(bx, by) - SOFTNESS) * 0.74 / pixel).clamp(0.0, 1.0);
            for c in 0..3 {
                let paper = top[c] as f32 + (bottom[c] as f32 - top[c] as f32) * y;
                out.push((paper + (ink[c] as f32 - paper) * bolt).round() as u8);
            }
            out.push((tile * 255.0).round() as u8);
        }
    }
    out
}
