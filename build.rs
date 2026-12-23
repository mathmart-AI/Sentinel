use resvg::{tiny_skia, usvg};
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/sentinel.svg");
    println!("cargo:rerun-if-changed=assets/windows.manifest");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let icon = usvg::Tree::from_str(
        include_str!("assets/sentinel.svg"),
        &usvg::Options::default(),
    )
    .unwrap();
    // Windows accepts PNG frames in an ICO. Derive every size from the app mark.
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let mut directory = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut frames = Vec::new();
    let msix = env::var_os("CARGO_FEATURE_STORE").is_some();
    let store_sizes = [44, 50, 88, 100, 150, 176, 200, 300, 600, 1080];
    for size in sizes
        .into_iter()
        .chain(store_sizes.into_iter().filter(|_| msix))
    {
        let scale = size as f32 / 64.;
        let mut pixels = tiny_skia::Pixmap::new(size, size).unwrap();
        resvg::render(
            &icon,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixels.as_mut(),
        );
        let png = pixels.encode_png().unwrap();
        if !sizes.contains(&size) {
            fs::write(out.join(format!("sentinel-{size}.png")), png).unwrap();
            continue;
        }
        if size == 64 {
            let rgba: Vec<u8> = pixels
                .pixels()
                .iter()
                .flat_map(|p| {
                    let c = p.demultiply();
                    [c.red(), c.green(), c.blue(), c.alpha()]
                })
                .collect();
            fs::write(out.join("icon.rgba"), rgba).unwrap();
        }
        directory.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        directory.extend((png.len() as u32).to_le_bytes());
        directory.extend(((6 + sizes.len() * 16 + frames.len()) as u32).to_le_bytes());
        frames.extend(png);
    }
    directory.extend(frames);
    let path = out.join("sentinel.ico");
    fs::write(&path, directory).unwrap();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let manifest = out.join("Sentinel.manifest");
        // Win32 assembly identities contain four numeric components only.
        let version = concat!(
            env!("CARGO_PKG_VERSION_MAJOR"),
            ".",
            env!("CARGO_PKG_VERSION_MINOR"),
            ".",
            env!("CARGO_PKG_VERSION_PATCH")
        );
        let xml = include_str!("assets/windows.manifest").replace("@VERSION@", version);
        fs::write(&manifest, xml).unwrap();
        winresource::WindowsResource::new()
            .set("ProductName", "Sentinel")
            .set(
                "FileDescription",
                if msix {
                    "Sentinel - Diagnostic Windows"
                } else {
                    "Sentinel - Maintenance Windows"
                },
            )
            .set("OriginalFilename", "Sentinel.exe")
            .set_icon(path.to_str().unwrap())
            .set_manifest_file(manifest.to_str().unwrap())
            .compile_for("Sentinel")
            .unwrap();
    }
}
