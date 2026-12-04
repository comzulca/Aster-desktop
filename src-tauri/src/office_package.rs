//! ZIP store-only writer for the fixed, individually bounded OPC parts.
//! No archive input, compression, verification bypass or ZIP64 is needed.

pub(crate) const MAX_ARCHIVE: usize = 4 * 1024 * 1024;

const UTF8: u16 = 0x0800;
const ZIP_VERSION: u16 = 20;
const DOS_DATE_1980_01_01: u16 = 33;

fn word(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn dword(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn header_fields(out: &mut Vec<u8>, checksum: u32, length: u32, name_len: u16) {
    word(out, ZIP_VERSION);
    word(out, UTF8);
    word(out, 0);
    word(out, 0);
    word(out, DOS_DATE_1980_01_01);
    dword(out, checksum);
    dword(out, length);
    dword(out, length);
    word(out, name_len);
    word(out, 0);
}

pub(crate) fn store<T: AsRef<[u8]>>(parts: &[(&str, T)]) -> Option<Vec<u8>> {
    let mut archive = Vec::new();
    let mut central_directory = Vec::new();
    let count = u16::try_from(parts.len()).ok()?;
    for (name, content) in parts {
        let data = content.as_ref();
        let size = u32::try_from(data.len()).ok()?;
        let name_len = u16::try_from(name.len()).ok()?;
        // Local header, directory header, names and end-of-directory record.
        if archive.len() + central_directory.len() + data.len() + 98 + 2 * name.len() > MAX_ARCHIVE
        {
            return None;
        }
        let checksum = crc32fast::hash(data);
        let offset = u32::try_from(archive.len()).ok()?;
        dword(&mut archive, 0x04034b50);
        header_fields(&mut archive, checksum, size, name_len);
        archive.extend_from_slice(name.as_bytes());
        archive.extend_from_slice(data);

        dword(&mut central_directory, 0x02014b50);
        word(&mut central_directory, ZIP_VERSION);
        header_fields(&mut central_directory, checksum, size, name_len);
        word(&mut central_directory, 0);
        word(&mut central_directory, 0);
        word(&mut central_directory, 0);
        dword(&mut central_directory, 0);
        dword(&mut central_directory, offset);
        central_directory.extend_from_slice(name.as_bytes());
    }
    let offset = u32::try_from(archive.len()).ok()?;
    let size = u32::try_from(central_directory.len()).ok()?;
    archive.extend_from_slice(&central_directory);
    dword(&mut archive, 0x06054b50);
    word(&mut archive, 0);
    word(&mut archive, 0);
    word(&mut archive, count);
    word(&mut archive, count);
    dword(&mut archive, size);
    dword(&mut archive, offset);
    word(&mut archive, 0);
    Some(archive)
}
