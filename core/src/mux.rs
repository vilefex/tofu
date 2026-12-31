//! Merges fragmented MP4 tracks (one video, any number of audio) into one file
//! without re-encoding. Media data is streamed, so memory use stays flat.

use crate::error::{Error, Result};
use crate::mp4::{be32, be64, children, locate, make_box, read_box, top_level, BoxPos};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

struct Input {
    file: BufReader<File>,
    ftyp: Vec<u8>,
    moov: Vec<u8>,
    movie_timescale: u32,
    /// (moof, mdat, decode time in seconds)
    fragments: Vec<(BoxPos, BoxPos, f64)>,
}

fn bad(what: &str) -> Error {
    Error::Invalid(format!("cannot merge: {what}"))
}

/// Offset of the field following the two timestamps of `mvhd`/`mdhd`/`tkhd` payloads.
fn after_times(boxed: &[u8]) -> usize {
    if boxed.get(8) == Some(&1) {
        8 + 4 + 16
    } else {
        8 + 4 + 8
    }
}

fn open(path: &Path) -> Result<Input> {
    let mut file = BufReader::with_capacity(1 << 16, File::open(path)?);
    let boxes = top_level(&mut file)?;
    let first = |k: &[u8; 4]| {
        boxes
            .iter()
            .copied()
            .find(|b| &b.kind == k)
            .ok_or_else(|| bad("not an MP4 file"))
    };
    let ftyp = read_box(&mut file, first(b"ftyp")?)?;
    let moov = read_box(&mut file, first(b"moov")?)?;
    let body = &moov[8..];
    let (ms, me) = locate(body, &[b"mvhd"]).ok_or_else(|| bad("no movie header"))?;
    let movie_timescale = be32(&body[ms..me], after_times(&body[ms..me]))?;
    let (ds, de) = locate(body, &[b"trak", b"mdia", b"mdhd"]).ok_or_else(|| bad("no media header"))?;
    let timescale = be32(&body[ds..de], after_times(&body[ds..de]))?;
    if timescale == 0 || movie_timescale == 0 {
        return Err(bad("zero timescale"));
    }

    let mut fragments = Vec::new();
    for pair in boxes.windows(2) {
        if &pair[0].kind == b"moof" && &pair[1].kind == b"mdat" {
            let moof = read_box(&mut file, pair[0])?;
            let time = match locate(&moof[8..], &[b"traf", b"tfdt"]) {
                Some((s, _)) if moof[8 + s + 8] == 1 => be64(&moof[8..], s + 12)?,
                Some((s, _)) => u64::from(be32(&moof[8..], s + 12)?),
                None => return Err(bad("fragment without decode time")),
            };
            fragments.push((pair[0], pair[1], time as f64 / f64::from(timescale)));
        }
    }
    if fragments.is_empty() {
        return Err(bad("file is not fragmented"));
    }
    Ok(Input {
        file,
        ftyp,
        moov,
        movie_timescale,
        fragments,
    })
}

fn put32(d: &mut [u8], at: usize, v: u32) -> Result<()> {
    d.get_mut(at..at + 4)
        .ok_or_else(|| bad("short box"))?
        .copy_from_slice(&v.to_be_bytes());
    Ok(())
}

/// Rescales a 32 or 64 bit duration field in place from one movie timescale to another.
fn rescale(d: &mut [u8], at: usize, wide: bool, from: u32, to: u32) -> Result<()> {
    if from == to {
        return Ok(());
    }
    let scale = |v: u64| (u128::from(v) * u128::from(to) / u128::from(from)) as u64;
    if wide {
        let v = be64(d, at)?;
        if v != u64::MAX {
            d[at..at + 8].copy_from_slice(&scale(v).to_be_bytes());
        }
    } else {
        let v = be32(d, at)?;
        if v != u32::MAX {
            put32(d, at, scale(u64::from(v)).min(u64::from(u32::MAX - 1)) as u32)?;
        }
    }
    Ok(())
}

fn build_moov(inputs: &[Input]) -> Result<Vec<u8>> {
    let timescale = inputs[0].movie_timescale;
    let mut traks = Vec::new();
    let mut trexes = Vec::new();
    let mut mvhd = Vec::new();
    let mut extra = Vec::new();
    for (i, input) in inputs.iter().enumerate() {
        let id = i as u32 + 1;
        let body = &input.moov[8..];
        for (kind, s, e) in children(body)? {
            match &kind {
                b"mvhd" if i == 0 => mvhd = body[s..e].to_vec(),
                b"trak" => {
                    let mut trak = body[s..e].to_vec();
                    let (ts, _) = locate(&trak[8..], &[b"tkhd"]).ok_or_else(|| bad("no track header"))?;
                    let tkhd = 8 + ts;
                    let wide = trak[tkhd + 8] == 1;
                    // tkhd: times, track_id, reserved, duration
                    let id_at = tkhd + after_times(&trak[tkhd..]);
                    put32(&mut trak, id_at, id)?;
                    rescale(&mut trak, id_at + 8, wide, input.movie_timescale, timescale)?;
                    if let Some((es, _)) = locate(&trak[8..], &[b"edts", b"elst"]) {
                        let elst = 8 + es;
                        let wide = trak[elst + 8] == 1;
                        let entry = if wide { 20 } else { 12 };
                        for n in 0..be32(&trak, elst + 12)? as usize {
                            rescale(&mut trak, elst + 16 + n * entry, wide, input.movie_timescale, timescale)?;
                        }
                    }
                    traks.extend(trak);
                }
                b"mvex" => {
                    for (k, a, b) in children(&body[s + 8..e])? {
                        if &k == b"trex" {
                            let mut trex = body[s + 8 + a..s + 8 + b].to_vec();
                            put32(&mut trex, 12, id)?;
                            trexes.extend(trex);
                        }
                    }
                }
                b"mvhd" => {}
                _ if i == 0 => extra.extend_from_slice(&body[s..e]),
                _ => {}
            }
        }
    }
    if mvhd.is_empty() || trexes.is_empty() {
        return Err(bad("missing movie header"));
    }
    let len = mvhd.len();
    put32(&mut mvhd, len - 4, inputs.len() as u32 + 1)?; // next_track_ID
    let mut payload = mvhd;
    payload.extend(traks);
    payload.extend(make_box(b"mvex", &trexes));
    payload.extend(extra);
    Ok(make_box(b"moov", &payload))
}

/// Gives the fragment its new track id and sequence number.
fn patch_moof(moof: &mut [u8], track: u32, sequence: u32, old_offset: u64, new_offset: u64) -> Result<()> {
    let (hs, _) = locate(&moof[8..], &[b"mfhd"]).ok_or_else(|| bad("no fragment header"))?;
    put32(moof, 8 + hs + 12, sequence)?;
    let (ts, _) = locate(&moof[8..], &[b"traf", b"tfhd"]).ok_or_else(|| bad("no track fragment"))?;
    let tfhd = 8 + ts;
    let flags = be32(moof, tfhd + 8)? & 0x00ff_ffff;
    put32(moof, tfhd + 12, track)?;
    if flags & 1 != 0 {
        // Absolute base offset: move it together with the fragment.
        let base = be64(moof, tfhd + 16)?;
        let moved = base.wrapping_sub(old_offset).wrapping_add(new_offset);
        moof.get_mut(tfhd + 16..tfhd + 24)
            .ok_or_else(|| bad("short box"))?
            .copy_from_slice(&moved.to_be_bytes());
    }
    Ok(())
}

/// Random access table so players can seek without scanning the file.
fn build_mfra(index: &[Vec<(u64, u64)>]) -> Vec<u8> {
    let mut payload = Vec::new();
    for (i, entries) in index.iter().enumerate() {
        let mut tfra = vec![1, 0, 0, 0]; // version 1
        tfra.extend((i as u32 + 1).to_be_bytes());
        tfra.extend(0u32.to_be_bytes()); // one byte traf/trun/sample numbers
        tfra.extend((entries.len() as u32).to_be_bytes());
        for (time, offset) in entries {
            tfra.extend(time.to_be_bytes());
            tfra.extend(offset.to_be_bytes());
            tfra.extend([1, 1, 1]);
        }
        payload.extend(make_box(b"tfra", &tfra));
    }
    let total = (payload.len() + 8 + 16) as u32;
    let mut mfro = vec![0; 4];
    mfro.extend(total.to_be_bytes());
    payload.extend(make_box(b"mfro", &mfro));
    make_box(b"mfra", &payload)
}

pub fn merge(sources: &[&Path], target: &Path, cancelled: &dyn Fn() -> bool) -> Result<()> {
    let mut inputs = sources.iter().map(|p| open(p)).collect::<Result<Vec<_>>>()?;
    let mut out = BufWriter::with_capacity(1 << 18, File::create(target)?);
    let moov = build_moov(&inputs)?;
    out.write_all(&inputs[0].ftyp)?;
    out.write_all(&moov)?;
    let mut written = (inputs[0].ftyp.len() + moov.len()) as u64;

    let mut next = vec![0usize; inputs.len()];
    let mut index = vec![Vec::new(); inputs.len()];
    let mut sequence = 0u32;
    // Interleave by decode time so audio and video stay close together on disk.
    while let Some(i) = (0..inputs.len())
        .filter(|&i| next[i] < inputs[i].fragments.len())
        .min_by(|&a, &b| {
            inputs[a].fragments[next[a]]
                .2
                .total_cmp(&inputs[b].fragments[next[b]].2)
        })
    {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let (moof_pos, mdat_pos, _) = inputs[i].fragments[next[i]];
        next[i] += 1;
        sequence += 1;
        let file = &mut inputs[i].file;
        let mut moof = read_box(file, moof_pos)?;
        patch_moof(&mut moof, i as u32 + 1, sequence, moof_pos.offset, written)?;
        let (ts, _) = locate(&moof[8..], &[b"traf", b"tfdt"]).ok_or_else(|| bad("no decode time"))?;
        let time = if moof[8 + ts + 8] == 1 {
            be64(&moof, ts + 20)?
        } else {
            u64::from(be32(&moof, ts + 20)?)
        };
        index[i].push((time, written));
        out.write_all(&moof)?;
        file.seek(SeekFrom::Start(mdat_pos.offset))?;
        if std::io::copy(&mut file.by_ref().take(mdat_pos.size), &mut out)? != mdat_pos.size {
            return Err(bad("truncated media data"));
        }
        written += moof.len() as u64 + mdat_pos.size;
    }
    out.write_all(&build_mfra(&index))?;
    out.flush()?;
    Ok(())
}
