use std::collections::{HashMap, HashSet};

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let value = self
            .bytes
            .get(..count)
            .ok_or("Truncated Steam app-info cache")?;
        self.bytes = &self.bytes[count..];
        Ok(value)
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn string(&mut self) -> Result<&'a str, String> {
        let length = self
            .bytes
            .iter()
            .position(|byte| *byte == 0)
            .ok_or("Unterminated Steam app-info string")?;
        let bytes = self.take(length + 1)?;
        std::str::from_utf8(&bytes[..length])
            .map_err(|error| format!("Invalid Steam app-info string: {error}"))
    }
}

pub(crate) fn platforms(
    bytes: &[u8],
    installed: &HashSet<String>,
) -> Result<HashMap<String, String>, String> {
    common_values(bytes, installed, "oslist")
}

pub(crate) fn titles(
    bytes: &[u8],
    selected: &HashSet<String>,
) -> Result<HashMap<String, String>, String> {
    common_values(bytes, selected, "name")
}

fn common_values(
    bytes: &[u8],
    selected: &HashSet<String>,
    field: &str,
) -> Result<HashMap<String, String>, String> {
    let mut reader = Reader { bytes };
    let version = reader.u32()?;
    if !matches!(version, 0x07564427..=0x07564429) {
        return Err(format!("Unsupported Steam app-info format: {version:#x}"));
    }
    reader.u32()?;
    let mut strings = None;
    if version == 0x07564429 {
        let offset = reader.take(8)?;
        let offset = u64::from_le_bytes([
            offset[0], offset[1], offset[2], offset[3], offset[4], offset[5], offset[6], offset[7],
        ]);
        let offset =
            usize::try_from(offset).map_err(|_| "Invalid Steam app-info string table offset")?;
        let mut table = Reader {
            bytes: bytes
                .get(offset..)
                .ok_or("Missing Steam app-info string table")?,
        };
        let count = table.u32()?;
        let mut names = Vec::new();
        for _ in 0..count {
            names.push(table.string()?);
        }
        strings = Some(names);
        reader.bytes = bytes
            .get(16..offset)
            .ok_or("Invalid Steam app-info string table offset")?;
    }
    let mut result = HashMap::new();
    loop {
        let id = reader.u32()?;
        if id == 0 {
            break;
        }
        let length = reader.u32()? as usize;
        let entry = reader.take(length)?;
        let id = id.to_string();
        if !selected.contains(&id) {
            continue;
        }
        // Entries before format 28 lack the additional 20-byte data hash.
        let header = if version == 0x07564427 { 40 } else { 60 };
        let data = entry
            .get(header..)
            .ok_or("Truncated Steam app-info entry header")?;
        if let Some(value) = read_common_value(data, strings.as_deref(), field)?
            .filter(|value| !value.trim().is_empty())
        {
            result.insert(id, value);
        }
    }
    Ok(result)
}

fn read_common_value(
    bytes: &[u8],
    strings: Option<&[&str]>,
    field: &str,
) -> Result<Option<String>, String> {
    let mut reader = Reader { bytes };
    let mut path = Vec::new();
    let mut result = None;
    loop {
        let kind = reader.take(1)?[0];
        if matches!(kind, 8 | 11) {
            if path.pop().is_none() {
                break;
            }
            continue;
        }
        let name = match strings {
            Some(strings) => strings
                .get(reader.u32()? as usize)
                .copied()
                .ok_or("Invalid Steam app-info key index")?,
            None => reader.string()?,
        };
        match kind {
            0 => {
                if path.len() >= 64 {
                    return Err("Steam app-info nesting exceeds 64 levels".into());
                }
                path.push(name);
            }
            1 => {
                let value = reader.string()?;
                if path == ["appinfo", "common"] && name == field {
                    result = Some(value.to_string());
                }
            }
            2 | 3 | 4 | 6 => {
                reader.take(4)?;
            }
            7 | 10 => {
                reader.take(8)?;
            }
            _ => return Err(format!("Unsupported Steam app-info value type: {kind}")),
        }
    }
    Ok(result)
}

#[cfg(test)]
#[path = "../tests/unit/runner_usage/steam_appinfo.rs"]
pub(crate) mod tests;
