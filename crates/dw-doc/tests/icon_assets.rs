use std::path::PathBuf;

use dw_doc::{encode_png_icns, encode_png_ico, rasterize_svg_to_png};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn packaging_ico_and_icns_assets_are_valid_and_synced_with_demen_svg() {
    let root = workspace_root();
    let svg_path = root.join("packaging/linux/demen.svg");
    let ico_path = root.join("packaging/windows/demen.ico");
    let icns_path = root.join("packaging/macos/Demen.icns");

    let svg = std::fs::read_to_string(&svg_path).expect("read packaging/linux/demen.svg");

    let ico_frames: Vec<(u32, Vec<u8>)> = [16u32, 32, 48, 256]
        .into_iter()
        .map(|sz| {
            let png = rasterize_svg_to_png(&svg, sz as f32 / 256.0).expect("rasterize ico png");
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
            (sz, png)
        })
        .collect();
    let expected_ico = encode_png_ico(&ico_frames);

    let icns_specs: [([u8; 4], u32); 6] = [
        (*b"icp4", 16),
        (*b"icp5", 32),
        (*b"icp6", 64),
        (*b"ic07", 128),
        (*b"ic08", 256),
        (*b"ic09", 512),
    ];
    let icns_frames: Vec<([u8; 4], Vec<u8>)> = icns_specs
        .into_iter()
        .map(|(tag, sz)| {
            let png = rasterize_svg_to_png(&svg, sz as f32 / 256.0).expect("rasterize icns png");
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
            (tag, png)
        })
        .collect();
    let expected_icns = encode_png_icns(&icns_frames);

    if std::env::var_os("DEMEN_REGEN_ICONS").is_some() {
        std::fs::write(&ico_path, &expected_ico).expect("write demen.ico");
        std::fs::write(&icns_path, &expected_icns).expect("write Demen.icns");
    }

    let disk_ico = std::fs::read(&ico_path).expect("packaging/windows/demen.ico must exist");
    assert!(disk_ico.starts_with(&[0, 0, 1, 0, 4, 0]));
    assert_eq!(disk_ico.len(), expected_ico.len());

    let disk_icns = std::fs::read(&icns_path).expect("packaging/macos/Demen.icns must exist");
    assert!(disk_icns.starts_with(b"icns"));
    let declared_len = u32::from_be_bytes([disk_icns[4], disk_icns[5], disk_icns[6], disk_icns[7]]);
    assert_eq!(declared_len as usize, disk_icns.len());
    assert_eq!(disk_icns.len(), expected_icns.len());
}
