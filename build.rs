use std::{env, path::PathBuf, process::Command};

fn main() {
    atlas();
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "android" {
        return;
    }
    println!("cargo:rerun-if-env-changed=ANDROID_NDK_HOME");
    let tools = PathBuf::from(env::var_os("ANDROID_NDK_HOME").expect("Set ANDROID_NDK_HOME"))
        .join("shader-tools")
        .join(if cfg!(target_os = "macos") {
            "darwin-x86_64"
        } else {
            "linux-x86_64"
        });
    for file in ["bench.vert", "bench.frag"] {
        let src = format!("shaders/{file}");
        println!("cargo:rerun-if-changed={src}");
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{file}.spv"));
        assert!(Command::new(tools.join("glslc"))
            .args(["--target-env=vulkan1.1", "-O", &src, "-o"])
            .arg(&out)
            .status()
            .unwrap()
            .success());
        assert!(Command::new(tools.join("spirv-val"))
            .args(["--target-env", "vulkan1.1"])
            .arg(&out)
            .status()
            .unwrap()
            .success());
    }
}

// One immutable atlas: ASCII glyph masks above a strip of roughness levels
// for the fixed 512x256 linear RGBE studio panorama supplied with the bench.
fn atlas() {
    println!("cargo:rerun-if-changed=assets/studio_ibl.hdr");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut pixels = vec![0u8; 1024 * 768 * 4];
    let font = fontdue::Font::from_bytes(
        epaint_default_fonts::UBUNTU_LIGHT,
        fontdue::FontSettings::default(),
    )
    .unwrap();
    let mut metrics = String::from("pub const GLYPHS:[[f32;7];95]=[\n");
    for i in 0..95 {
        let (m, b) = font.rasterize((32 + i) as u8 as char, 48.);
        let x = (i % 16) * 64 + 4;
        let y = (i / 16) * 80 + 4;
        assert!(m.width < 58 && m.height < 72);
        for row in 0..m.height {
            for col in 0..m.width {
                pixels[4 * ((y + row) * 1024 + x + col)] = b[row * m.width + col];
            }
        }
        let record = [
            x as f32,
            y as f32,
            m.width as f32,
            m.height as f32,
            m.xmin as f32,
            m.ymin as f32,
            m.advance_width,
        ];
        metrics.push_str(&format!("{record:?},\n"));
    }
    metrics.push_str("];");
    std::fs::write(out.join("glyphs.rs"), metrics).unwrap();
    let hdr = include_bytes!("assets/studio_ibl.hdr");
    let rgb = hdr
        .strip_prefix(b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 256 +X 512\n")
        .unwrap();
    assert_eq!(rgb.len(), 512 * 256 * 4);
    let mut level: Vec<[f32; 3]> = rgb
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| [0, 1, 2].map(|c| p[c] as f32 * 2f32.powi(i32::from(p[3]) - 136)))
        .collect();
    for l in 0..=7 {
        let w = 512 >> l;
        let x = 1024 - 2 * w;
        for (idx, p) in level.iter().enumerate() {
            let start = 4 * ((512 + idx / w) * 1024 + x + idx % w);
            for c in 0..3 {
                pixels[start + c] = ((p[c] / 16.).sqrt() * 255.).round() as u8;
            }
        }
        let mut next = Vec::new();
        for j in 0..w / 4 {
            for i in 0..w / 2 {
                let a = j * 2 * w + 2 * i;
                next.push([0, 1, 2].map(|c| {
                    (level[a][c] + level[a + 1][c] + level[a + w][c] + level[a + w + 1][c]) * 0.25
                }));
            }
        }
        level = next;
    }
    std::fs::write(out.join("atlas.rgba"), pixels).unwrap();
}
