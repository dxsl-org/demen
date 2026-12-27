//! Pure-Rust build script embedding `packaging/windows/demen.ico` as a native Win32
//! `RT_GROUP_ICON` / `RT_ICON` resource into `demen.exe` on Windows MSVC (zero external crates).

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../packaging/windows/demen.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir
        .join("..")
        .join("..")
        .join("packaging")
        .join("windows")
        .join("demen.ico");

    let Ok(ico) = fs::read(&ico_path) else {
        println!(
            "cargo:warning=demen.ico not found at {}; skipping Win32 icon embedding",
            ico_path.display()
        );
        return;
    };

    match build_win32_icon_res(&ico) {
        Ok(res_bytes) => {
            let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
            let res_path = out_dir.join("demen-icon.res");
            fs::write(&res_path, res_bytes).expect("write demen-icon.res");
            println!("cargo:rustc-link-arg-bin=demen={}", res_path.display());
        }
        Err(msg) => {
            println!("cargo:warning=failed building Win32 icon resource: {msg}");
        }
    }
}

fn build_win32_icon_res(ico: &[u8]) -> Result<Vec<u8>, String> {
    if ico.len() < 6 {
        return Err("ico shorter than 6 bytes".to_owned());
    }
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let ico_type = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if reserved != 0 || ico_type != 1 || count == 0 {
        return Err(format!(
            "invalid ICO header (type={ico_type}, count={count})"
        ));
    }
    let dir_end = 6 + count * 16;
    if ico.len() < dir_end {
        return Err("ico directory truncated".to_owned());
    }

    let mut res = Vec::with_capacity(ico.len() + 256);
    // Mandatory 32-byte null resource header for 32-bit .res format
    write_res_record(&mut res, 0, 0, 0, 0, &[]);

    let mut grp_dir = Vec::with_capacity(6 + count * 14);
    grp_dir.extend_from_slice(&0u16.to_le_bytes());
    grp_dir.extend_from_slice(&1u16.to_le_bytes());
    grp_dir.extend_from_slice(&(count as u16).to_le_bytes());

    for i in 0..count {
        let entry = &ico[6 + i * 16..6 + (i + 1) * 16];
        let img_len = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let img_off = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        let img_end = img_off
            .checked_add(img_len)
            .ok_or_else(|| "ico entry offset overflow".to_owned())?;
        if img_end > ico.len() {
            return Err(format!("ico entry {i} out of bounds"));
        }
        let icon_id = (i + 1) as u16;
        // RT_ICON = 3
        write_res_record(&mut res, 3, icon_id, 0x1010, 0x0409, &ico[img_off..img_end]);

        // GRPICONDIRENTRY: first 12 bytes of ICONDIRENTRY + 2-byte resource ID
        grp_dir.extend_from_slice(&entry[..12]);
        grp_dir.extend_from_slice(&icon_id.to_le_bytes());
    }

    // RT_GROUP_ICON = 14, ordinal ID 1 (primary executable & file-association icon index 0)
    write_res_record(&mut res, 14, 1, 0x1030, 0x0409, &grp_dir);
    Ok(res)
}

fn write_res_record(
    buf: &mut Vec<u8>,
    type_id: u16,
    name_id: u16,
    mem_flags: u16,
    lang_id: u16,
    data: &[u8],
) {
    buf.extend_from_slice(&(data.len() as u32).to_le_bytes()); // DataSize (unpadded)
    buf.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize (32 bytes)
    buf.extend_from_slice(&[0xFF, 0xFF]);
    buf.extend_from_slice(&type_id.to_le_bytes()); // Type (ordinal)
    buf.extend_from_slice(&[0xFF, 0xFF]);
    buf.extend_from_slice(&name_id.to_le_bytes()); // Name (ordinal)
    buf.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    buf.extend_from_slice(&mem_flags.to_le_bytes()); // MemoryFlags
    buf.extend_from_slice(&lang_id.to_le_bytes()); // LanguageId
    buf.extend_from_slice(&0u32.to_le_bytes()); // Version
    buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    buf.extend_from_slice(data);
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}
