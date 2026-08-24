use anyhow::Context as _;
use anyhow::anyhow;
use quick_xml::de::from_str;
use serde::{Deserialize, Serialize};
use tokio::fs;
use tokio::process::Command;

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "snake_case", rename = "iso_project")]
pub struct IsoProject {
    #[serde(rename = "@image_name")]
    pub image_name: String,
    #[serde(rename = "@cue_sheet")]
    pub cue_sheet: String,
    track: Vec<Track>,
}

impl IsoProject {
    pub fn flatten(&self) -> anyhow::Result<Vec<File>> {
        let mut result: Vec<File> = Vec::new();
        let data = self
            .track
            .iter()
            .find(|t| t.r#type == "data")
            .ok_or(anyhow::anyhow!("Missing data track"))?;

        for entry in data.directory_tree.field.iter() {
            match entry {
                DirEntry::File(file) => {
                    result.push(file.clone());
                }
                DirEntry::Dir(dir) => rflatten(dir, &mut result),
                DirEntry::Dummy(_) => { /* do nothing */ }
            }
        }

        Ok(result)
    }

    pub fn remove_offsets(&mut self) -> anyhow::Result<()> {
        let data = self
            .track
            .iter_mut()
            .find(|t| t.r#type == "data")
            .ok_or(anyhow::anyhow!("Missing data track"))?;

        for entry in data.directory_tree.field.iter_mut() {
            match entry {
                DirEntry::File(file) => {
                    file.offs = None;
                }
                DirEntry::Dir(dir) => rremove_offsets(dir),
                DirEntry::Dummy(_) => { /* do nothing */ }
            }
        }

        Ok(())
    }
}

fn rflatten(dir: &Dir, result: &mut Vec<File>) {
    for entry in dir.field.iter() {
        match entry {
            DirEntry::File(file) => {
                result.push(file.clone());
            }
            DirEntry::Dir(dir) => rflatten(dir, result),
            DirEntry::Dummy(_) => { /* do nothing */ }
        }
    }
}

fn rremove_offsets(dir: &mut Dir) {
    for entry in dir.field.iter_mut() {
        match entry {
            DirEntry::File(file) => {
                file.offs = None;
            }
            DirEntry::Dir(dir) => rremove_offsets(dir),
            DirEntry::Dummy(_) => { /* do nothing */ }
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "snake_case")]
struct Track {
    #[serde(rename = "@type")]
    r#type: String,
    directory_tree: DirectoryTree,
    #[serde(skip_serializing_if = "Option::is_none")]
    identifiers: Option<Identifiers>,
    #[serde(skip_serializing_if = "Option::is_none")]
    license: Option<License>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_attributes: Option<DefaultAttributes>,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "snake_case")]
enum DirEntry {
    Dir(Dir),
    File(File),
    Dummy(Dummy),
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "snake_case")]
struct DirectoryTree {
    #[serde(rename = "$value")]
    field: Vec<DirEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Identifiers {
    #[serde(rename = "@system")]
    pub system: String,

    #[serde(rename = "@application")]
    pub application: String,

    #[serde(rename = "@volume")]
    pub volume: String,

    #[serde(rename = "@publisher")]
    pub publisher: String,

    #[serde(rename = "@data_preparer")]
    pub data_preparer: String,

    #[serde(rename = "@copyright")]
    pub copyright: String,

    #[serde(rename = "@creation_date")]
    pub creation_date: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct License {
    #[serde(rename = "@file")]
    pub file: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DefaultAttributes {
    #[serde(rename = "@gmt_offs")]
    pub gmt_offs: i32,

    #[serde(rename = "@xa_attrib")]
    pub xa_attrib: i32,

    #[serde(rename = "@xa_perm")]
    pub xa_perm: i32,

    #[serde(rename = "@xa_gid")]
    pub xa_gid: i32,

    #[serde(rename = "@xa_uid")]
    pub xa_uid: i32,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "snake_case")]
struct Dir {
    #[serde(rename = "$value")]
    field: Vec<DirEntry>,
    #[serde(rename = "@name")]
    _name: String,
    #[serde(rename = "@source")]
    _source: String,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "snake_case")]
pub struct File {
    #[serde(rename = "@name")]
    pub name: String,
    #[serde(rename = "@source")]
    pub source: String,
    #[serde(rename = "@offs")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offs: Option<u32>,
    #[serde(rename = "@type")]
    _type: String,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "snake_case")]
pub struct Dummy {
    #[serde(rename = "@sectors")]
    pub sectors: u32,
    #[serde(rename = "@type")]
    pub sector_type: u32,
}

#[derive(Debug)]
pub enum Entry {
    File {
        name: String,
        length: u32,
        lba: u32,
        _timecode: String,
        _bytes: u64,
        _source: String,
    },
    Dir {
        _name: String,
        _lba: u32,
        _timecode: String,
    },
    Xa {
        name: String,
        length: u32,
        lba: u32,
        _timecode: String,
        _bytes: u64,
        _source: String,
    },
    DirEnd(String),
    Dummy {
        name: String,
        length: u32,
        lba: u32,
        _timecode: String,
        _bytes: u64,
    },
}

#[derive(Debug)]
pub struct LbaLog {
    pub bin_file: String,
    pub cue_file: String,
    pub entries: Vec<Entry>,
}

async fn parse_lba_log() -> anyhow::Result<LbaLog> {
    let content = fs::read_to_string("extract/lba.txt").await?;
    let mut log = LbaLog {
        bin_file: String::new(),
        cue_file: String::new(),
        entries: Vec::new(),
    };

    for line in content.lines() {
        let trimmed = line.trim();

        // Parse header metadata
        if let Some(val) = trimmed.strip_prefix("Image bin file:") {
            log.bin_file = val.trim().to_string();
            continue;
        }
        if let Some(val) = trimmed.strip_prefix("Image cue file:") {
            log.cue_file = val.trim().to_string();
            continue;
        }

        let mut cols = trimmed.split('|').map(|x| x.trim());
        let entry_type = match cols.next() {
            Some(t) => t,
            None => continue,
        };

        match entry_type {
            "File" | "XA" | "Dummy" => {
                // Columns: Type  Name  Length  LBA  Timecode  Bytes  SourceFile
                let name = match cols.next() {
                    Some(v) => v.to_string(),
                    None => continue,
                };
                let length: u32 = match cols.next().and_then(|v| v.parse().ok()) {
                    Some(v) => v,
                    None => continue,
                };
                let lba: u32 = match cols.next().and_then(|v| v.parse().ok()) {
                    Some(v) => v,
                    None => continue,
                };
                let timecode = match cols.next() {
                    Some(v) => v.to_string(),
                    None => continue,
                };
                let bytes: u64 = match cols.next().and_then(|v| v.parse().ok()) {
                    Some(v) => v,
                    None => continue,
                };
                let source = cols.next().unwrap_or("").to_string();

                if entry_type == "XA" {
                    log.entries.push(Entry::Xa {
                        name,
                        length,
                        lba,
                        _timecode: timecode,
                        _bytes: bytes,
                        _source: source,
                    });
                } else if entry_type == "File" {
                    log.entries.push(Entry::File {
                        name,
                        length,
                        lba,
                        _timecode: timecode,
                        _bytes: bytes,
                        _source: source,
                    });
                } else {
                    log.entries.push(Entry::Dummy {
                        name,
                        length,
                        lba,
                        _timecode: timecode,
                        _bytes: bytes,
                    });
                }
            }
            "Dir" => {
                // Columns: Type  Name  (optional: LBA  Timecode)
                let name = match cols.next() {
                    Some(v) => v.to_string(),
                    None => continue,
                };
                let lba: u32 = cols.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let timecode = cols.next().unwrap_or("").to_string();
                log.entries.push(Entry::Dir {
                    _name: name,
                    _lba: lba,
                    _timecode: timecode,
                });
            }
            "End" => {
                let name = cols.next().unwrap_or("").to_string();
                log.entries.push(Entry::DirEnd(name));
            }
            _ => {}
        }
    }

    Ok(log)
}

async fn xml_file() -> anyhow::Result<IsoProject> {
    let xml = fs::read_to_string("extract/out.xml").await?;

    Ok(from_str(&xml)?)
}

async fn get_lba() -> anyhow::Result<LbaLog> {
    let binf = find_bin("mkpsxiso").await?;

    let output = Command::new(binf)
        .arg("extract/new.xml")
        .arg("-y")
        .arg("-lba")
        .arg("extract/lba.txt")
        .arg("-noisogen")
        .output()
        .await?;

    if !output.status.success() {
        return Err(anyhow!(String::from_utf8_lossy(&output.stdout).to_string()));
    }

    parse_lba_log().await
}

const SECTOR_OFFSETS_ADDRESS: u32 = 0x80044f6c;
const EXECUTABLE_BASE: u32 = 0x8000f800;
const SECTOR_OFFSETS_LEN: usize = 2382;
const EXECUTABLE_NAME: &str = "SLES_039.36";

// The sector offset table has to be captured from the pristine executable,
// right after extraction and before any patches are applied. Patches are
// free to touch the same file (and even the same table), so reading it any
// later would mean matching against offsets that no longer describe the
// original disc layout.
pub async fn read_sector_table(rom_name: &str) -> anyhow::Result<(Vec<u32>, Vec<u16>)> {
    let exe_path = format!("extract/{}/{}", rom_name, EXECUTABLE_NAME);
    let main_buf = fs::read(&exe_path).await?;

    let sector_offsets_index = (SECTOR_OFFSETS_ADDRESS - EXECUTABLE_BASE) as usize;
    let file_sizes_index = sector_offsets_index + SECTOR_OFFSETS_LEN * 4;

    let mut sector_offsets: Vec<u32> = Vec::with_capacity(SECTOR_OFFSETS_LEN);
    for i in 0..SECTOR_OFFSETS_LEN {
        let off = sector_offsets_index + i * 4;
        sector_offsets.push(u32::from_le_bytes(main_buf[off..off + 4].try_into()?));
    }

    let mut file_sizes: Vec<u16> = Vec::with_capacity(SECTOR_OFFSETS_LEN);
    for i in 0..SECTOR_OFFSETS_LEN {
        let off = file_sizes_index + i * 2;
        file_sizes.push(u16::from_le_bytes(main_buf[off..off + 2].try_into()?));
    }

    Ok((sector_offsets, file_sizes))
}

// The game engine reads a table of (lba, size) pairs baked into the main
// executable to locate files directly by sector, bypassing the CD
// filesystem. Any patch that changes a file's size shifts everything after
// it, so this table has to be recomputed after patching and before the
// final mkpsxiso build. `sector_offsets`/`file_sizes` must be the table
// captured via `read_sector_table` before patches ran, since they're used to
// match each slot back to its original file.
pub async fn fix_lba(
    rom_name: &str,
    sector_offsets: &[u32],
    file_sizes: &[u16],
) -> anyhow::Result<()> {
    let iso_project = xml_file().await?;
    let file_map = iso_project.flatten()?;

    let mut new_xml = iso_project.clone();
    new_xml.remove_offsets()?;

    let xml_string = quick_xml::se::to_string(&new_xml)?;
    fs::write("extract/new.xml", xml_string.into_bytes()).await?;

    let lba = get_lba().await?;

    let exe_path = format!("extract/{}/{}", rom_name, EXECUTABLE_NAME);
    let mut main_buf = fs::read(&exe_path).await?;

    let sector_offsets_index = (SECTOR_OFFSETS_ADDRESS - EXECUTABLE_BASE) as usize;
    let file_sizes_index = sector_offsets_index + SECTOR_OFFSETS_LEN * 4;

    let mut sector_offsets = sector_offsets.to_vec();
    let mut file_sizes = file_sizes.to_vec();

    for i in 0..SECTOR_OFFSETS_LEN {
        let offset = sector_offsets[i];

        if offset == 0 {
            continue;
        }

        let file = file_map
            .iter()
            .find(|x| x.offs == Some(offset))
            .context("missing file")?;

        let (modified_offset, modified_size) = lba
            .entries
            .iter()
            .find_map(|x| match x {
                Entry::File {
                    name,
                    length,
                    lba,
                    _timecode: _,
                    _bytes: _,
                    _source: _,
                } => match name.split(';').next()? == file.name {
                    true => Some((*lba, *length)),
                    false => None,
                },
                Entry::Xa {
                    name,
                    length,
                    lba,
                    _timecode: _,
                    _bytes: _,
                    _source: _,
                } => match name.split(';').next()? == file.name {
                    true => Some((*lba, *length)),
                    false => None,
                },
                _ => None,
            })
            .context("can't find matching file")?;

        sector_offsets[i] = modified_offset;
        file_sizes[i] = modified_size as u16;
    }

    for (i, v) in sector_offsets.iter().enumerate() {
        let off = sector_offsets_index + i * 4;
        main_buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in file_sizes.iter().enumerate() {
        let off = file_sizes_index + i * 2;
        main_buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }

    fs::write(&exe_path, main_buf).await?;

    Ok(())
}

async fn exists(exec: &str) -> bool {
    Command::new(exec)
        .output()
        .await
        .map(|x| x.status.success())
        .unwrap_or(false)
}

async fn find_bin(name: &str) -> anyhow::Result<String> {
    if exists(name).await {
        return Ok(String::from(name));
    }

    let built = format!("./{name}");
    if exists(&built).await {
        return Ok(built);
    }

    let built = format!("mkpsxiso/build/{name}");
    if exists(&built).await {
        return Ok(built);
    }

    Err(anyhow::anyhow!("Can't find {}", name))
}

pub async fn extract(path: &std::path::PathBuf) -> anyhow::Result<()> {
    let bin = find_bin("dumpsxiso").await?;

    let file_name = path
        .file_name()
        .context("failed to get file_name")?
        .to_str()
        .context("failed to convert file name to string")?;

    let output = Command::new(bin)
        .arg("-x")
        .arg(format!("extract/{}/", file_name))
        .arg("-s")
        .arg("extract/out.xml")
        .arg("-pt")
        .arg("--lba")
        .arg(path)
        .output()
        .await?;

    if !output.status.success() {
        return Err(anyhow!(String::from_utf8_lossy(&output.stdout).to_string()));
    }

    Ok(())
}

pub async fn build(rom_name: &str, filename: String) -> anyhow::Result<()> {
    let binf = find_bin("mkpsxiso").await?;

    let bin = format!("patched/{}/{}/new.bin", rom_name, filename);
    let cue = format!("patched/{}/{}/new.cue", rom_name, filename);

    let output = Command::new(binf)
        .arg("-o")
        .arg(&bin)
        .arg("-c")
        .arg(&cue)
        .arg("extract/new.xml")
        .arg("-y")
        .output()
        .await?;

    if !output.status.success() {
        return Err(anyhow!(String::from_utf8_lossy(&output.stdout).to_string()));
    }

    Ok(())
}
