use std::{env, fs, path::PathBuf};

#[path = "src/logo.rs"]
mod logo;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/logo.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ico = PathBuf::from(env::var("OUT_DIR").unwrap()).join("trtmenu.ico");
    fs::write(&ico, make_ico(&[16, 20, 24, 32, 48, 64, 128])).expect("écriture de l'icône");
    winresource::WindowsResource::new()
        .set_icon(ico.to_str().unwrap())
        .compile()
        .expect("compilation des ressources Windows");
}

fn make_ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&s| {
            let rgba = logo::render(s, [44, 44, 50], [6, 6, 8], [255, 255, 255]);
            let mut b = Vec::new();
            for v in [40u32, s, s * 2] {
                b.extend(v.to_le_bytes());
            }
            b.extend(1u16.to_le_bytes());
            b.extend(32u16.to_le_bytes());
            b.extend([0u8; 24]);
            for row in rgba.chunks_exact(s as usize * 4).rev() {
                for p in row.chunks_exact(4) {
                    b.extend([p[2], p[1], p[0], p[3]]);
                }
            }
            let mask_row = (s as usize).div_ceil(32) * 4;
            b.extend(vec![0u8; mask_row * s as usize]);
            b
        })
        .collect();

    let mut out = vec![0, 0, 1, 0];
    out.extend((sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (&s, img) in sizes.iter().zip(&images) {
        out.extend([s as u8, s as u8, 0, 0]);
        out.extend(1u16.to_le_bytes());
        out.extend(32u16.to_le_bytes());
        out.extend((img.len() as u32).to_le_bytes());
        out.extend(offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in images {
        out.extend(img);
    }
    out
}
