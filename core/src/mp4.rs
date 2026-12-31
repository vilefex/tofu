//! Minimal ISO-BMFF reading: exactly what fragmented MP4 (YouTube DASH) needs.

use crate::error::{Error, Result};
use std::io::{Read, Seek, SeekFrom};

/// Location of a box inside a file.
#[derive(Debug, Clone, Copy)]
pub struct BoxPos {
    pub kind: [u8; 4],
    pub offset: u64,
    pub size: u64,
}

pub fn top_level<R: Read + Seek>(r: &mut R) -> Result<Vec<BoxPos>> {
    let end = r.seek(SeekFrom::End(0))?;
    let mut out = Vec::new();
    let mut offset = 0u64;
    while offset + 8 <= end {
        r.seek(SeekFrom::Start(offset))?;
        let mut head = [0u8; 8];
        r.read_exact(&mut head)?;
        let mut size = u64::from(be32(&head, 0)?);
        let kind = [head[4], head[5], head[6], head[7]];
        if size == 1 {
            let mut large = [0u8; 8];
            r.read_exact(&mut large)?;
            size = u64::from_be_bytes(large);
        } else if size == 0 {
            size = end - offset;
        }
        if size < 8 || offset.checked_add(size).is_none_or(|e| e > end) {
            return Err(Error::Invalid("truncated MP4 file".into()));
        }
        out.push(BoxPos { kind, offset, size });
        offset += size;
    }
    Ok(out)
}

pub fn read_box<R: Read + Seek>(r: &mut R, pos: BoxPos) -> Result<Vec<u8>> {
    // Only metadata boxes are loaded in memory; media data is streamed.
    if pos.size > 64 * 1024 * 1024 {
        return Err(Error::Invalid("unreasonably large MP4 box".into()));
    }
    let mut buf = vec![0; pos.size as usize];
    r.seek(SeekFrom::Start(pos.offset))?;
    r.read_exact(&mut buf)?;
    Ok(buf)
}

/// Child boxes of the payload `data` as (kind, start, end) including headers.
pub fn children(data: &[u8]) -> Result<Vec<([u8; 4], usize, usize)>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 8 <= data.len() {
        let size = be32(data, at)? as usize;
        if size < 8 || at + size > data.len() {
            return Err(Error::Invalid("malformed MP4 box".into()));
        }
        out.push(([data[at + 4], data[at + 5], data[at + 6], data[at + 7]], at, at + size));
        at += size;
    }
    Ok(out)
}

/// Byte range of the first box found along `path`, searching inside `data`.
pub fn locate(data: &[u8], path: &[&[u8; 4]]) -> Option<(usize, usize)> {
    let (first, rest) = path.split_first()?;
    let (_, start, end) = children(data).ok()?.into_iter().find(|c| &c.0 == *first)?;
    if rest.is_empty() {
        return Some((start, end));
    }
    let (s, e) = locate(&data[start + 8..end], rest)?;
    Some((start + 8 + s, start + 8 + e))
}

pub fn make_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 8);
    out.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

pub fn be32(d: &[u8], at: usize) -> Result<u32> {
    let b = d
        .get(at..at + 4)
        .ok_or_else(|| Error::Invalid("short MP4 box".into()))?;
    Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

pub fn be64(d: &[u8], at: usize) -> Result<u64> {
    Ok((u64::from(be32(d, at)?) << 32) | u64::from(be32(d, at + 4)?))
}

/// One media segment listed by a `sidx` box.
#[derive(Debug, PartialEq)]
pub struct Segment {
    pub offset: u64,
    pub size: u64,
    pub seconds: f64,
}

/// Parses a `sidx` box that starts at `file_offset` in its file.
pub fn parse_sidx(sidx: &[u8], file_offset: u64) -> Result<Vec<Segment>> {
    if sidx.get(4..8) != Some(b"sidx".as_slice()) {
        return Err(Error::Invalid("segment index not found".into()));
    }
    let box_size = u64::from(be32(sidx, 0)?);
    let version = sidx.get(8).copied().unwrap_or(0);
    let timescale = be32(sidx, 16)?;
    if timescale == 0 {
        return Err(Error::Invalid("bad segment index".into()));
    }
    let (first_offset, mut at) = if version == 0 {
        (u64::from(be32(sidx, 24)?), 28)
    } else {
        (be64(sidx, 28)?, 36)
    };
    let count = be32(sidx, at)? & 0xffff;
    at += 4;
    let mut offset = file_offset + box_size + first_offset;
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let reference = be32(sidx, at)?;
        if reference & 0x8000_0000 != 0 {
            return Err(Error::Invalid("hierarchical segment index is not supported".into()));
        }
        let size = u64::from(reference);
        let seconds = f64::from(be32(sidx, at + 4)?) / f64::from(timescale);
        out.push(Segment { offset, size, seconds });
        offset += size;
        at += 12;
    }
    Ok(out)
}
