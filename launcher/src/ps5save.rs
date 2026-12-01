//! Bringing a save over from the PS5 version of the game (Saves page, "Import PS5 save").
//!
//! Both consoles write the same save file (it starts with `ASAV`). The Xbox version keeps it in
//! a container of two blobs: `Save Game Data`, the file itself, and `Save Game Header`, 296 bytes
//! that repeat a few of the file's fields and carry two check values. The game lists a slot only
//! when both check values are right, so the header is built here the way the game builds it.
//!
//! The file has to be the readable one, copied out of the console while the game has the save
//! mounted (docs/ps5-save-import.md). The `sdimg_*` files in the console's save folder are
//! encrypted images and cannot be used.
use std::path::{Path, PathBuf};

/// What a save file starts with.
const MAGIC: &[u8; 4] = b"ASAV";
/// Size of the file's own header; the packed save follows it.
const FILE_HEADER: usize = 0x170;
/// Size of the `Save Game Header` blob.
const HEADER: usize = 0x128;
/// The header's first field.
const HEADER_KIND: u32 = 6;
/// Manual slots are `SARC0000` to `SARC0014`; `SARC0015` is the autosave.
const MANUAL_SLOTS: u32 = 15;
const BLOBS: [&str; 2] = ["Save Game Data", "Save Game Header"];
/// Largest file taken for a save (the runtime's own limit for one container update).
const MAX_SAVE: u64 = 16 << 20;
/// What a file that cannot be a save is answered with.
const NOT_A_SAVE: &str = "this is not a readable save file (it does not start with ASAV). The sdimg_ files from the console are encrypted; copy the save while the game has it open";

/// The game's hash for these values: Jenkins one-at-a-time over the bytes taken as signed, seeded
/// with `seed`.
pub fn hash(bytes: &[u8], seed: u32) -> u32 {
    let mut h = seed;
    for &b in bytes {
        h = h.wrapping_add(b as i8 as i32 as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_mul(9);
    h ^= h >> 11;
    h.wrapping_mul(0x8001)
}

/// The header's own check value (its bytes 12..16), over its fields in the game's order.
pub fn header_check(header: &[u8; HEADER]) -> u32 {
    [(0x10, 8), (0x24, 0x100), (0x18, 4), (0x1c, 4), (0x20, 4), (8, 4)]
        .iter()
        .fold(0, |seed, &(at, len)| hash(&header[at..at + len], seed))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Why a file is not a save this can bring over, in words for the page.
pub fn check(file: &[u8]) -> Result<(), String> {
    if file.len() < FILE_HEADER || &file[..4] != MAGIC {
        return Err(NOT_A_SAVE.into());
    }
    if u32_at(file, 0x168) as usize != file.len() {
        return Err("this save file is incomplete (it was copied while the game was still writing it). Copy it again while loading the save".into());
    }
    if u32_at(file, 8) != 1 {
        return Err("this is the game's settings or profile file, not a save slot. Pick the file named SARC and four digits".into());
    }
    Ok(())
}

/// What the save calls itself (its mission or place), for the page.
pub fn title(file: &[u8]) -> String {
    let units: Vec<u16> = file[0x28..0x128].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
    String::from_utf16_lossy(&units)
}

/// The two blobs of slot `slot` from a PS5 save file: the file with the slot's name and number
/// in it, and its header.
pub fn convert(file: &[u8], slot: u32) -> Result<(Vec<u8>, Vec<u8>), String> {
    check(file)?;
    let mut data = file.to_vec();
    data[0x128..0x130].copy_from_slice(slot_name(slot).as_bytes());
    data[0x15c..0x160].copy_from_slice(&slot.to_le_bytes());
    let mut h = [0u8; HEADER];
    h[0..4].copy_from_slice(&HEADER_KIND.to_le_bytes());
    h[4..8].copy_from_slice(&(data.len() as u32).to_le_bytes());
    h[8..12].copy_from_slice(&hash(&data, 0).to_le_bytes());
    // when it was saved
    h[0x10..0x18].copy_from_slice(&data[0x20..0x28]);
    h[0x18..0x1c].copy_from_slice(&data[0x154..0x158]);
    // packed and unpacked sizes
    h[0x1c..0x24].copy_from_slice(&data[0x18..0x20]);
    h[0x24..0x124].copy_from_slice(&data[0x28..0x128]);
    let check = header_check(&h);
    h[12..16].copy_from_slice(&check.to_le_bytes());
    Ok((data, h.to_vec()))
}

fn slot_name(slot: u32) -> String {
    format!("SARC{slot:04}")
}

/// The container's folder name, as the runtime names it: the name, `~`, and the 64-bit FNV-1a of
/// the name.
fn container_folder(name: &str) -> String {
    let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("{name}~{hash:016x}")
}

/// The runtime's manifest of a container version: length-prefixed strings.
fn manifest(name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for s in [name, name].into_iter().chain(BLOBS) {
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }
    out
}

/// The folder the game's containers are in: under `<data>\<title>\saves\<user>\<config>`, the one
/// written to last (the user who played last).
pub fn containers_dir(data_dir: &Path) -> Option<PathBuf> {
    let dirs = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect::<Vec<_>>();
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for title in dirs(data_dir) {
        for user in dirs(&title.join("saves")) {
            for config in dirs(&user) {
                let newest = dirs(&config).iter().filter_map(|c| c.metadata().ok()?.modified().ok()).max();
                if let Some(t) = newest {
                    found.push((t, config));
                }
            }
        }
    }
    found.into_iter().max_by_key(|(t, _)| *t).map(|(_, p)| p)
}

/// True when a container folder holds nothing the game would list or still needs: it is absent
/// or empty, or holds only unfinished versions (`*.new`, which the runtime removes on sight). A
/// failed import leaves at most that behind, and the slot can be used again.
fn unused(container: &Path) -> bool {
    match std::fs::read_dir(container) {
        Ok(entries) => entries.into_iter().all(|e| e.is_ok_and(|e| e.file_name().to_string_lossy().ends_with(".new"))),
        Err(_) => !container.exists(),
    }
}

/// The first manual slot nothing in `dir` uses. A slot is taken by its container with anything
/// finished in it, by a container in the runtime's older layout (a folder named just `SARC0000`,
/// which the runtime converts, and then deletes, when the game next opens the saves) and by any
/// other entry of that slot's name (`SARC0000~<hash>.gone` and the like).
pub fn free_slot(dir: &Path) -> Option<u32> {
    let names: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    (0..MANUAL_SLOTS).find(|&s| {
        let name = slot_name(s);
        let ours = container_folder(&name);
        let prefix = format!("{name}~");
        let taken = names.iter().any(|f| if f.eq_ignore_ascii_case(&ours) { !unused(&dir.join(f)) } else { f.eq_ignore_ascii_case(&name) || f.len() >= prefix.len() && f.is_char_boundary(prefix.len()) && f[..prefix.len()].eq_ignore_ascii_case(&prefix) });
        !taken
    })
}

/// Writes `bytes` to `path` and has them on the disk before returning, as the runtime does.
fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Writes `file` (a readable PS5 save) into the first free manual slot of `dir`. Says which slot
/// it is and what the save is called. Nothing that is there is overwritten, and a write that
/// fails leaves the slot free.
pub fn import_into(file: &Path, dir: &Path) -> Result<String, String> {
    let slot = free_slot(dir).ok_or("all fifteen manual slots are taken; delete one in the game first")?;
    // The size first: an encrypted image from the console can be gigabytes, and nothing that
    // large is read (or written into the saves).
    let len = std::fs::metadata(file).map_err(|e| format!("{}: {e}", file.display()))?.len();
    if len < FILE_HEADER as u64 || len > MAX_SAVE {
        let size = if len > MAX_SAVE { format!(" (it is {} MB; a save is a few MB)", len >> 20) } else { String::new() };
        return Err(format!("{NOT_A_SAVE}{size}"));
    }
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (data, header) = convert(&bytes, slot)?;
    let name = slot_name(slot);
    let container = dir.join(container_folder(&name));
    if !unused(&container) {
        return Err(format!("Slot {} is already in use. Start the game once, then import again.", slot + 1));
    }
    // A version the runtime only reads once it is whole: written as `.new`, then renamed.
    let staged = container.join("v1.new");
    let io = |e: std::io::Error| format!("{}: {e}", container.display());
    if staged.exists() {
        // Left by an import that failed.
        std::fs::remove_dir_all(&staged).map_err(io)?;
    }
    let written = std::fs::create_dir_all(&staged)
        .and_then(|_| write_synced(&staged.join("0"), &data))
        .and_then(|_| write_synced(&staged.join("1"), &header))
        .and_then(|_| write_synced(&staged.join("manifest"), &manifest(&name)))
        .and_then(|_| std::fs::rename(&staged, container.join("v1")));
    if let Err(e) = written {
        // Only what this import made goes: `remove_dir` takes the container only when it is empty.
        let _ = std::fs::remove_dir_all(&staged);
        let _ = std::fs::remove_dir(&container);
        return Err(io(e));
    }
    Ok(format!("Imported \"{}\" into slot {} of the profile that played last. Find it in the game's Load menu.", title(&bytes), slot + 1))
}

/// [`import_into`] the folder of the user who played last, after copying that folder to
/// `<save-backups>\<date>-before-import`. Without that copy nothing is imported.
pub fn import(file: &Path, data_dir: &Path) -> Result<String, String> {
    import_with_backup(file, data_dir, &crate::saves::backup_root(""))
}

/// [`import`] with the folder the copy of the saves goes under.
fn import_with_backup(file: &Path, data_dir: &Path, backups: &Path) -> Result<String, String> {
    let dir = containers_dir(data_dir).ok_or("no saves yet: start the game once and let it save, then import")?;
    // Refused before anything is copied: a full slot list, or a file that is no save.
    free_slot(&dir).ok_or("all fifteen manual slots are taken; delete one in the game first")?;
    let len = std::fs::metadata(file).map_err(|e| format!("{}: {e}", file.display()))?.len();
    if len < FILE_HEADER as u64 || len > MAX_SAVE {
        return import_into(file, &dir);
    }
    check(&std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?)?;
    let copy = backups.join(format!("{}-before-import", crate::saves::now_stamp()));
    if let Err(e) = crate::saves::copy_tree(&dir, &copy) {
        let _ = std::fs::remove_dir_all(&copy);
        return Err(format!("the saves could not be copied to {} first ({e}), so nothing was imported", copy.display()));
    }
    let said = import_into(file, &dir)?;
    Ok(format!("{said} The saves as they were are copied to {}.", copy.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A header the Xbox version wrote for its `Player` container: the fields that are set, and
    /// the two check values it carried.
    fn player_header() -> ([u8; HEADER], u32) {
        let mut h = [0u8; HEADER];
        h[0..4].copy_from_slice(&6u32.to_le_bytes());
        h[4..8].copy_from_slice(&0x7dcu32.to_le_bytes());
        h[8..12].copy_from_slice(&[0xc4, 0xab, 0x47, 0x90]);
        h[0x10..0x14].copy_from_slice(&[0xac, 0x71, 0x0c, 0x6b]);
        h[0x20..0x24].copy_from_slice(&0x7dcu32.to_le_bytes());
        for (i, c) in "Player".encode_utf16().enumerate() {
            h[0x24 + i * 2..0x26 + i * 2].copy_from_slice(&c.to_le_bytes());
        }
        (h, u32::from_le_bytes([0xc8, 0xe3, 0xfd, 0xda]))
    }

    #[test]
    fn header_check_matches_the_games() {
        let (h, want) = player_header();
        assert_eq!(header_check(&h), want);
    }

    #[test]
    fn bytes_count_as_signed() {
        // 0xff adds -1, not 255.
        assert_ne!(hash(&[0xff], 0), hash(&[0x7f], 0));
        let mut h: u32 = 0u32.wrapping_sub(1);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        h = h.wrapping_mul(9);
        h ^= h >> 11;
        assert_eq!(hash(&[0xff], 0), h.wrapping_mul(0x8001));
    }

    fn save_file() -> Vec<u8> {
        let mut f = vec![0u8; FILE_HEADER + 64];
        f[..4].copy_from_slice(MAGIC);
        f[4..8].copy_from_slice(&1u32.to_le_bytes());
        f[8..12].copy_from_slice(&1u32.to_le_bytes());
        f[0x18..0x1c].copy_from_slice(&64u32.to_le_bytes());
        f[0x1c..0x20].copy_from_slice(&4096u32.to_le_bytes());
        f[0x20..0x24].copy_from_slice(&0x6b0c_e72fu32.to_le_bytes());
        for (i, c) in "Gear Up".encode_utf16().enumerate() {
            f[0x28 + i * 2..0x2a + i * 2].copy_from_slice(&c.to_le_bytes());
        }
        f[0x128..0x130].copy_from_slice(b"SARC0001");
        f[0x15c] = 1;
        let len = f.len() as u32;
        f[0x168..0x16c].copy_from_slice(&len.to_le_bytes());
        f[FILE_HEADER..].iter_mut().enumerate().for_each(|(i, b)| *b = (i * 37) as u8);
        f
    }

    #[test]
    fn a_converted_save_passes_the_games_checks() {
        let (data, header) = convert(&save_file(), 4).unwrap();
        assert_eq!(&data[0x128..0x130], b"SARC0004");
        assert_eq!(u32_at(&data, 0x15c), 4);
        let h: [u8; HEADER] = header.clone().try_into().unwrap();
        assert_eq!(u32_at(&header, 0), 6);
        assert_eq!(u32_at(&header, 4) as usize, data.len());
        assert_eq!(u32_at(&header, 8), hash(&data, 0));
        assert_eq!(u32_at(&header, 12), header_check(&h));
        assert_eq!(&header[0x10..0x18], &data[0x20..0x28]);
        assert_eq!(title(&data), "Gear Up");
    }

    #[test]
    fn other_files_are_refused_with_a_reason() {
        assert!(check(&[0u8; 4096]).unwrap_err().contains("encrypted"));
        let mut cut = save_file();
        cut.truncate(FILE_HEADER + 10);
        assert!(check(&cut).unwrap_err().contains("incomplete"));
        let mut settings = save_file();
        settings[8] = 2;
        assert!(check(&settings).unwrap_err().contains("settings"));
    }

    #[test]
    fn import_takes_the_first_free_slot() {
        let root = std::env::temp_dir().join(format!("sp-ps5save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("7952987A").join("saves").join("0009000000000001").join("config");
        std::fs::create_dir_all(dir.join(container_folder("SARC0000")).join("v1")).unwrap();
        let file = root.join("SARC0001");
        std::fs::write(&file, save_file()).unwrap();
        assert_eq!(containers_dir(&root), Some(dir.clone()));
        let backups = std::env::temp_dir().join(format!("sp-ps5save-backups-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&backups);
        let said = import_with_backup(&file, &root, &backups).unwrap();
        assert!(said.contains("Gear Up") && said.contains("slot 2"), "{said}");
        // The saves as they were are copied first.
        let copies: Vec<_> = std::fs::read_dir(&backups).unwrap().flatten().map(|e| e.path()).collect();
        assert_eq!(copies.len(), 1);
        assert!(copies[0].file_name().unwrap().to_string_lossy().ends_with("-before-import"));
        assert!(copies[0].join(container_folder("SARC0000")).join("v1").is_dir());
        assert!(!copies[0].join("SARC0001~f3a9b5e1a0576e49").exists());
        let _ = std::fs::remove_dir_all(&backups);
        // The folder name the runtime gives SARC0001.
        let v1 = dir.join("SARC0001~f3a9b5e1a0576e49").join("v1");
        assert_eq!(std::fs::read(v1.join("manifest")).unwrap(), manifest("SARC0001"));
        assert_eq!(std::fs::read(v1.join("1")).unwrap().len(), HEADER);
        assert!(!dir.join("SARC0001~f3a9b5e1a0576e49").join("v1.new").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sp-ps5save-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_save_in_the_older_layout_keeps_its_slot() {
        let root = tmp("old-layout");
        let dir = root.join("config");
        // Slot 1 as an earlier runtime kept it: a folder of the bare name with its blobs.
        let old = dir.join("SARC0000");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join(".display"), b"Chapter 1").unwrap();
        std::fs::write(old.join("Save%20Game%20Data"), b"mine").unwrap();
        // Slot 2 was deleted in the game and its folder is still there.
        std::fs::create_dir_all(dir.join(format!("{}.gone", container_folder("SARC0001")))).unwrap();
        assert_eq!(free_slot(&dir), Some(2));
        let file = root.join("SARC0005");
        std::fs::write(&file, save_file()).unwrap();
        let said = import_into(&file, &dir).unwrap();
        assert!(said.contains("slot 3"), "{said}");
        assert!(dir.join(container_folder("SARC0002")).join("v1").join("manifest").is_file());
        assert!(!dir.join(container_folder("SARC0000")).exists(), "nothing is written beside the older save");
        assert_eq!(std::fs::read(old.join("Save%20Game%20Data")).unwrap(), b"mine");
        assert_eq!(std::fs::read(old.join(".display")).unwrap(), b"Chapter 1");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_failed_import_does_not_take_the_slot() {
        let root = tmp("leftover");
        let dir = root.join("config");
        // What a failed import left: a container with only an unfinished version, and an empty one.
        let left = dir.join(container_folder("SARC0000"));
        std::fs::create_dir_all(left.join("v1.new")).unwrap();
        std::fs::write(left.join("v1.new").join("0"), b"half").unwrap();
        std::fs::create_dir_all(dir.join(container_folder("SARC0001"))).unwrap();
        assert_eq!(free_slot(&dir), Some(0));
        let file = root.join("SARC0005");
        std::fs::write(&file, save_file()).unwrap();
        let said = import_into(&file, &dir).unwrap();
        assert!(said.contains("slot 1"), "{said}");
        assert_eq!(std::fs::read(left.join("v1").join("1")).unwrap().len(), HEADER);
        assert!(!left.join("v1.new").exists());
        // A container with a finished version, or with anything else in it, is taken.
        assert_eq!(free_slot(&dir), Some(1));
        std::fs::write(dir.join(container_folder("SARC0001")).join("note.txt"), b"x").unwrap();
        assert_eq!(free_slot(&dir), Some(2));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_too_large_for_a_save_is_refused_unread() {
        let root = tmp("large");
        let dir = root.join("config");
        std::fs::create_dir_all(&dir).unwrap();
        let file = root.join("sdimg_SARC0000");
        // Starts like a save, and is far too long to be one.
        let f = std::fs::File::create(&file).unwrap();
        std::io::Write::write_all(&mut &f, &save_file()).unwrap();
        f.set_len(MAX_SAVE + 1).unwrap();
        drop(f);
        let e = import_into(&file, &dir).unwrap_err();
        assert!(e.contains("encrypted") && e.contains("16 MB"), "{e}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "nothing is written");
        let small = root.join("small");
        std::fs::write(&small, b"ASAV").unwrap();
        assert!(import_into(&small, &dir).unwrap_err().contains("encrypted"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }
}
