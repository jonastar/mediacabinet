//! Where a file's video can be cut without encoding it: its keyframes, read
//! from the container's own index at scan time (`docs/streaming.md`). MKV
//! lists them in its Cues and MP4 in its `stss` box, so this reads a few KB
//! rather than the whole file. Files without either (TS, fragmented MP4) get
//! no list.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use crate::mp4::{self, be32, child, table};

/// Cues this many times as dense as the frames, or more, list frames rather
/// than keyframes (Jellyfin #18644): one every second frame is already absurd.
const MOST_CUES_PER_FRAME: f64 = 0.5;
/// Cues whose blocks are checked to be keyframes, spread through the file.
const CUES_CHECKED: usize = 8;
/// Largest `moov` read; a feature film's is a few MB.
const LARGEST_MOOV: u64 = 64 << 20;

/// The video's keyframes in milliseconds on the file's own timeline, rounded
/// down, keeping only the first at or after each whole second: segments are
/// cut at whole seconds, so the rest would never be used. None when the file
/// has no index to read, or one that can't be trusted.
pub fn read(path: &Path, duration: Option<f64>, frame_rate: Option<f64>) -> Option<Vec<u32>> {
    match read_times(path, duration, frame_rate) {
        Ok(Some(times)) => Some(thin(&times)),
        Ok(None) => None,
        Err(e) => {
            tracing::debug!(path = %path.display(), error = %e, "no keyframe index");
            None
        }
    }
}

/// Keyframes in seconds, from a stored list.
pub fn decode(blob: &[u8]) -> Vec<f64> {
    blob.chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64 / 1000.0)
        .collect()
}

pub fn encode(times: &[u32]) -> Vec<u8> {
    times.iter().flat_map(|t| t.to_le_bytes()).collect()
}

fn read_times(
    path: &Path,
    duration: Option<f64>,
    frame_rate: Option<f64>,
) -> io::Result<Option<Vec<f64>>> {
    let mut file = BufReader::new(File::open(path)?);
    let mut magic = [0u8; 8];
    file.read_exact(&mut magic)?;
    file.seek(SeekFrom::Start(0))?;
    let times = if magic[..4] == [0x1A, 0x45, 0xDF, 0xA3] {
        matroska(&mut file, duration, frame_rate)?
    } else if &magic[4..8] == b"ftyp" {
        mp4(&mut file)?
    } else {
        None
    };
    Ok(times.filter(|t| !t.is_empty()))
}

fn thin(times: &[f64]) -> Vec<u32> {
    let mut ms: Vec<u32> = times
        .iter()
        .filter(|t| t.is_finite() && **t >= 0.0)
        // To the microsecond first, so 522.689 isn't 522.688999….
        .map(|t| ((t * 1e6).round() as u64 / 1000) as u32)
        .collect();
    ms.sort_unstable();
    ms.dedup();
    let mut out: Vec<u32> = Vec::new();
    for t in ms {
        // Kept when a whole second falls after the one before, up to this one.
        match out.last() {
            Some(&last) if t / 1000 * 1000 <= last => {}
            _ => out.push(t),
        }
    }
    out
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

// Matroska --------------------------------------------------------------

const SEGMENT: u32 = 0x1853_8067;
const SEEK_HEAD: u32 = 0x114D_9B74;
const SEEK: u32 = 0x4DBB;
const SEEK_ID: u32 = 0x53AB;
const SEEK_POSITION: u32 = 0x53AC;
const INFO: u32 = 0x1549_A966;
const TIMESTAMP_SCALE: u32 = 0x2A_D7B1;
const TRACKS: u32 = 0x1654_AE6B;
const TRACK_ENTRY: u32 = 0xAE;
const TRACK_NUMBER: u32 = 0xD7;
const TRACK_TYPE: u32 = 0x83;
const CUES: u32 = 0x1C53_BB6B;
const CUE_POINT: u32 = 0xBB;
const CUE_TIME: u32 = 0xB3;
const CUE_TRACK_POSITIONS: u32 = 0xB7;
const CUE_TRACK: u32 = 0xF7;
const CUE_CLUSTER_POSITION: u32 = 0xF1;
const CUE_RELATIVE_POSITION: u32 = 0xF0;
const CLUSTER: u32 = 0x1F43_B675;
const CLUSTER_TIMESTAMP: u32 = 0xE7;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK_GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
const REFERENCE_BLOCK: u32 = 0xFB;

/// An element's ID, with its length marker kept, as IDs are written.
fn element_id(r: &mut impl Read) -> io::Result<u32> {
    let mut first = [0u8; 1];
    r.read_exact(&mut first)?;
    let len = first[0].leading_zeros() as usize + 1;
    if len > 4 {
        return Err(invalid("bad element ID"));
    }
    let mut id = first[0] as u32;
    for _ in 1..len {
        r.read_exact(&mut first)?;
        id = id << 8 | first[0] as u32;
    }
    Ok(id)
}

/// A variable-length number with its marker removed; None for "unknown",
/// all ones.
fn vint(r: &mut impl Read) -> io::Result<Option<u64>> {
    let mut byte = [0u8; 1];
    r.read_exact(&mut byte)?;
    let len = byte[0].leading_zeros() as usize + 1;
    if len > 8 {
        return Err(invalid("bad size"));
    }
    let mut value = (byte[0] as u64) & (0xFF >> len);
    let mut all_ones = value == (0xFF >> len);
    for _ in 1..len {
        r.read_exact(&mut byte)?;
        value = value << 8 | byte[0] as u64;
        all_ones &= byte[0] == 0xFF;
    }
    Ok((!all_ones).then_some(value))
}

/// An element's ID and data size, the reader left at its data.
fn header(r: &mut impl Read) -> io::Result<(u32, Option<u64>)> {
    Ok((element_id(r)?, vint(r)?))
}

fn uint(data: &[u8]) -> u64 {
    data.iter().fold(0, |n, b| n << 8 | *b as u64)
}

/// The children of an element held in memory: ID and data.
fn children(mut data: &[u8]) -> Vec<(u32, &[u8])> {
    let mut out = Vec::new();
    while !data.is_empty() {
        let mut r = data;
        let Ok((id, Some(size))) = header(&mut r) else {
            break;
        };
        let Some(body) = r.get(..size as usize) else {
            break;
        };
        out.push((id, body));
        data = &r[size as usize..];
    }
    out
}

fn read_body(r: &mut (impl Read + Seek), size: u64, limit: u64) -> io::Result<Vec<u8>> {
    if size > limit {
        return Err(invalid("element too large"));
    }
    let mut data = vec![0; size as usize];
    r.read_exact(&mut data)?;
    Ok(data)
}

struct Cue {
    seconds: f64,
    cluster: u64,
    relative: Option<u64>,
}

fn matroska(
    r: &mut (impl Read + Seek),
    duration: Option<f64>,
    frame_rate: Option<f64>,
) -> io::Result<Option<Vec<f64>>> {
    let (_, size) = header(r)?;
    r.seek(SeekFrom::Current(
        size.ok_or_else(|| invalid("EBML header"))? as i64,
    ))?;
    let (id, _) = header(r)?;
    if id != SEGMENT {
        return Err(invalid("no segment"));
    }
    let segment = r.stream_position()?;

    let mut scale = 1_000_000u64;
    let mut video_track = None;
    let mut cues_at = None;
    let mut seek_heads = Vec::new();
    let mut seen = Vec::new();
    let mut found_info = false;
    let mut found_tracks = false;
    // The top level up to the first cluster; SeekHeads say where the rest is.
    let mut pending = vec![segment];
    let mut walked = false;
    while let Some(at) = pending.pop() {
        if seen.contains(&at) {
            continue;
        }
        seen.push(at);
        r.seek(SeekFrom::Start(at))?;
        loop {
            let pos = r.stream_position()?;
            let Ok((id, size)) = header(r) else {
                break;
            };
            let Some(size) = size else {
                break;
            };
            match id {
                SEEK_HEAD => {
                    let data = read_body(r, size, 1 << 20)?;
                    for (id, seek) in children(&data) {
                        if id != SEEK {
                            continue;
                        }
                        let fields = children(seek);
                        let target = fields.iter().find(|(i, _)| *i == SEEK_ID).map(|f| f.1);
                        let position = fields
                            .iter()
                            .find(|(i, _)| *i == SEEK_POSITION)
                            .map(|f| segment + uint(f.1));
                        match (target.map(uint), position) {
                            (Some(t), Some(p)) if t == CUES as u64 => cues_at = cues_at.or(Some(p)),
                            (Some(t), Some(p))
                                if t == SEEK_HEAD as u64
                                    || (t == INFO as u64 && !found_info)
                                    || (t == TRACKS as u64 && !found_tracks) =>
                            {
                                seek_heads.push(p)
                            }
                            _ => {}
                        }
                    }
                }
                INFO => {
                    found_info = true;
                    let data = read_body(r, size, 1 << 20)?;
                    if let Some((_, s)) =
                        children(&data).into_iter().find(|c| c.0 == TIMESTAMP_SCALE)
                    {
                        scale = uint(s).max(1);
                    }
                }
                TRACKS => {
                    found_tracks = true;
                    let data = read_body(r, size, 16 << 20)?;
                    video_track = children(&data)
                        .into_iter()
                        .filter(|c| c.0 == TRACK_ENTRY)
                        .map(|(_, entry)| children(entry))
                        .find(|fields| fields.iter().any(|(i, d)| *i == TRACK_TYPE && uint(d) == 1))
                        .and_then(|fields| {
                            fields
                                .iter()
                                .find(|(i, _)| *i == TRACK_NUMBER)
                                .map(|f| uint(f.1))
                        });
                }
                CUES => {
                    cues_at = Some(pos);
                    r.seek(SeekFrom::Current(size as i64))?;
                }
                // Only the walk from the segment's start stops at clusters;
                // a SeekHead looked up elsewhere is read on its own.
                CLUSTER => break,
                _ => {
                    r.seek(SeekFrom::Current(size as i64))?;
                }
            }
            if walked {
                break;
            }
        }
        walked = true;
        pending.append(&mut seek_heads);
    }

    let (Some(cues_at), Some(track)) = (cues_at, video_track) else {
        return Ok(None);
    };
    r.seek(SeekFrom::Start(cues_at))?;
    let (id, size) = header(r)?;
    if id != CUES {
        return Err(invalid("Cues not where the SeekHead says"));
    }
    let data = read_body(r, size.ok_or_else(|| invalid("Cues size"))?, 64 << 20)?;
    let mut cues: Vec<Cue> = Vec::new();
    for (id, point) in children(&data) {
        if id != CUE_POINT {
            continue;
        }
        let fields = children(point);
        let Some(time) = fields.iter().find(|f| f.0 == CUE_TIME).map(|f| uint(f.1)) else {
            continue;
        };
        for (_, positions) in fields.iter().filter(|f| f.0 == CUE_TRACK_POSITIONS) {
            let p = children(positions);
            let get = |id| p.iter().find(|f| f.0 == id).map(|f| uint(f.1));
            if get(CUE_TRACK) != Some(track) {
                continue;
            }
            let Some(cluster) = get(CUE_CLUSTER_POSITION) else {
                continue;
            };
            cues.push(Cue {
                seconds: time as f64 * scale as f64 / 1e9,
                cluster: segment + cluster,
                relative: get(CUE_RELATIVE_POSITION),
            });
        }
    }
    if cues.is_empty() {
        return Ok(None);
    }

    // Cues on every frame, or on blocks that aren't keyframes, aren't trusted.
    if let (Some(duration), Some(rate)) = (duration, frame_rate)
        && cues.len() as f64 > duration * rate * MOST_CUES_PER_FRAME
    {
        tracing::debug!(cues = cues.len(), "Cues list nearly every frame");
        return Ok(None);
    }
    let step = (cues.len() / CUES_CHECKED).max(1);
    for cue in cues.iter().step_by(step).take(CUES_CHECKED) {
        let time = (cue.seconds * 1e9 / scale as f64).round() as i64;
        if !is_keyframe(r, cue, track, time)? {
            tracing::debug!(seconds = cue.seconds, "a cue isn't on a keyframe");
            return Ok(None);
        }
    }
    Ok(Some(cues.iter().map(|c| c.seconds).collect()))
}

/// Whether the cue's block is the track's keyframe at `time` (in the file's
/// timestamp units).
fn is_keyframe(r: &mut (impl Read + Seek), cue: &Cue, track: u64, time: i64) -> io::Result<bool> {
    r.seek(SeekFrom::Start(cue.cluster))?;
    let (id, size) = header(r)?;
    if id != CLUSTER {
        return Ok(false);
    }
    let start = r.stream_position()?;
    let end = size.map(|s| start + s);
    let mut cluster_time = None;
    // Blocks before the cued one are skipped unread; the cluster's timestamp
    // is read wherever it is (a CRC-32 may come first).
    let skip_to = cue.relative.map(|r| start + r);
    for _ in 0..4096 {
        if end.is_some_and(|e| r.stream_position().is_ok_and(|p| p >= e)) {
            break;
        }
        let at = r.stream_position()?;
        let Ok((id, Some(size))) = header(r) else {
            break;
        };
        if id != CLUSTER_TIMESTAMP && skip_to.is_some_and(|to| at < to) {
            r.seek(SeekFrom::Current(size as i64))?;
            continue;
        }
        match id {
            CLUSTER_TIMESTAMP => cluster_time = Some(uint(&read_body(r, size, 8)?) as i64),
            SIMPLE_BLOCK | BLOCK_GROUP => {
                let data = read_body(r, size, 64 << 20)?;
                let (block, simple) = if id == SIMPLE_BLOCK {
                    (&data[..], true)
                } else {
                    match children(&data).into_iter().find(|c| c.0 == BLOCK) {
                        Some((_, b)) => (b, false),
                        None => continue,
                    }
                };
                let mut b = block;
                let Ok(Some(number)) = vint(&mut b) else {
                    continue;
                };
                if number != track || b.len() < 3 {
                    continue;
                }
                let at = cluster_time.unwrap_or(0) + i16::from_be_bytes([b[0], b[1]]) as i64;
                if at < time {
                    continue;
                }
                if at > time {
                    return Ok(false);
                }
                return Ok(if simple {
                    b[2] & 0x80 != 0
                } else {
                    !children(&data).iter().any(|c| c.0 == REFERENCE_BLOCK)
                });
            }
            CLUSTER => break,
            _ => {
                r.seek(SeekFrom::Current(size as i64))?;
            }
        }
    }
    Ok(false)
}

// MP4 -------------------------------------------------------------------

/// The `moov` box's data, wherever it is in the file.
fn find_moov(r: &mut (impl Read + Seek)) -> io::Result<Option<Vec<u8>>> {
    let len = r.seek(SeekFrom::End(0))?;
    let mut at = 0;
    while at + 8 <= len {
        r.seek(SeekFrom::Start(at))?;
        let mut head = [0u8; 16];
        r.read_exact(&mut head[..8])?;
        let mut size = u32::from_be_bytes(head[..4].try_into().unwrap()) as u64;
        let mut header = 8;
        if size == 1 {
            r.read_exact(&mut head[8..16])?;
            size = u64::from_be_bytes(head[8..16].try_into().unwrap());
            header = 16;
        } else if size == 0 {
            size = len - at;
        }
        if size < header {
            return Err(invalid("bad box size"));
        }
        if &head[4..8] == b"moov" {
            return Ok(Some(read_body(r, size - header, LARGEST_MOOV)?));
        }
        at += size;
    }
    Ok(None)
}

fn mp4(r: &mut (impl Read + Seek)) -> io::Result<Option<Vec<f64>>> {
    let Some(moov) = find_moov(r)? else {
        return Ok(None);
    };
    Ok(mp4_keyframes(&moov))
}

fn mp4_keyframes(moov: &[u8]) -> Option<Vec<f64>> {
    let movie_scale = child(moov, &[b"mvhd"]).and_then(|m| match m.first()? {
        1 => be32(m, 20),
        _ => be32(m, 12),
    });
    let trak = mp4::video_trak(moov)?;
    let mdhd = child(trak, &[b"mdia", b"mdhd"])?;
    let scale = match mdhd.first()? {
        1 => be32(mdhd, 20)?,
        _ => be32(mdhd, 12)?,
    } as f64;
    let stbl = child(trak, &[b"mdia", b"minf", b"stbl"])?;

    // Decode times, then presentation times.
    let (_, stts) = table(child(stbl, &[b"stts"])?, 8)?;
    let mut dts: Vec<i64> = Vec::new();
    let mut t = 0i64;
    for row in stts {
        let (count, delta) = (be32(row, 0)?, be32(row, 4)? as i64);
        for _ in 0..count {
            dts.push(t);
            t += delta;
        }
    }
    if dts.is_empty() {
        // Fragmented: the samples are in the fragments.
        return None;
    }
    let mut offsets = vec![0i64; dts.len()];
    if let Some((_, ctts)) = child(stbl, &[b"ctts"]).and_then(|c| table(c, 8)) {
        let mut i = 0;
        for row in ctts {
            // Version 0 says unsigned, but writers put signed offsets there too.
            let (count, offset) = (be32(row, 0)?, be32(row, 4)? as i32 as i64);
            for _ in 0..count {
                if let Some(o) = offsets.get_mut(i) {
                    *o = offset;
                }
                i += 1;
            }
        }
    }
    let (shift, delay) = mp4::edit_start(trak, movie_scale)?;
    let pts = |i: usize| (dts[i] + offsets[i] - shift) as f64 / scale + delay;

    let times: Vec<f64> = match child(stbl, &[b"stss"]).and_then(|s| table(s, 4)) {
        Some((_, rows)) => rows
            .into_iter()
            .filter_map(|row| be32(row, 0))
            .filter_map(|n| (n as usize).checked_sub(1).filter(|i| *i < dts.len()))
            .map(pts)
            .collect(),
        // No table: every sample is a keyframe.
        None => (0..dts.len()).map(pts).collect(),
    };
    Some(times)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// An element, its size written in eight bytes as muxers often do.
    fn el(id: u32, data: &[u8]) -> Vec<u8> {
        let mut out: Vec<u8> = id
            .to_be_bytes()
            .into_iter()
            .skip_while(|b| *b == 0)
            .collect();
        out.push(0x01);
        out.extend(&(data.len() as u64).to_be_bytes()[1..]);
        out.extend(data);
        out
    }

    fn num(id: u32, n: u64) -> Vec<u8> {
        el(id, &n.to_be_bytes())
    }

    fn cat(parts: &[Vec<u8>]) -> Vec<u8> {
        parts.concat()
    }

    /// A Matroska file: a video track (2) and an audio track (1), a cluster
    /// with a keyframe at 0 and 2 s and an inter frame at 1 s, and Cues on
    /// `cue_times` (milliseconds), all pointing at the cluster. Cues go at
    /// the end behind a second SeekHead when `at_end`.
    fn matroska_file(cue_times: &[u64], at_end: bool) -> Vec<u8> {
        let block = |track: u8, ms: i16, key: bool| {
            let mut b = vec![0x80 | track];
            b.extend(ms.to_be_bytes());
            b.push(if key {
                0x80
            } else {
                0
            });
            b.extend([0u8; 4]);
            el(SIMPLE_BLOCK, &b)
        };
        let info = el(INFO, &num(TIMESTAMP_SCALE, 1_000_000));
        let tracks = el(
            TRACKS,
            &cat(&[
                el(
                    TRACK_ENTRY,
                    &cat(&[num(TRACK_NUMBER, 1), num(TRACK_TYPE, 2)]),
                ),
                el(
                    TRACK_ENTRY,
                    &cat(&[num(TRACK_NUMBER, 2), num(TRACK_TYPE, 1)]),
                ),
            ]),
        );
        let cluster = el(
            CLUSTER,
            &cat(&[
                num(CLUSTER_TIMESTAMP, 0),
                block(1, 0, true),
                block(2, 0, true),
                block(2, 1000, false),
                // A keyframe in a BlockGroup: no ReferenceBlock.
                el(BLOCK_GROUP, &el(BLOCK, &block(2, 2000, true)[9..])),
            ]),
        );
        let seek = |id: u32, pos: u64| {
            el(
                SEEK,
                &cat(&[el(SEEK_ID, &id.to_be_bytes()), num(SEEK_POSITION, pos)]),
            )
        };
        // Segment-relative positions. Each SeekHead is padded to a fixed size
        // with a Void element, as muxers leave room for one.
        const HEAD: u64 = 128;
        let padded = |e: Vec<u8>| {
            let void = el(0xEC, &vec![0; HEAD as usize - e.len() - 9]);
            cat(&[e, void])
        };
        let cluster_at = HEAD + (info.len() + tracks.len()) as u64;
        let cues = el(
            CUES,
            &cue_times
                .iter()
                .flat_map(|t| {
                    el(
                        CUE_POINT,
                        &cat(&[
                            num(CUE_TIME, *t),
                            el(
                                CUE_TRACK_POSITIONS,
                                &cat(&[num(CUE_TRACK, 2), num(CUE_CLUSTER_POSITION, cluster_at)]),
                            ),
                        ]),
                    )
                })
                .collect::<Vec<u8>>(),
        );
        let end = cluster_at + cluster.len() as u64;
        let (head, tail) = if at_end {
            let first = padded(el(
                SEEK_HEAD,
                &cat(&[seek(SEEK_HEAD, end), seek(INFO, HEAD)]),
            ));
            let second = padded(el(SEEK_HEAD, &seek(CUES, end + HEAD)));
            (first, cat(&[second, cues]))
        } else {
            // A SeekHead pointing past the end is ignored.
            let head = el(
                SEEK_HEAD,
                &cat(&[seek(CUES, end), seek(SEEK_HEAD, 1 << 40)]),
            );
            (padded(head), cues)
        };
        let segment = cat(&[head, info, tracks, cluster, tail]);
        cat(&[el(0x1A45_DFA3, &[]), el(SEGMENT, &segment)])
    }

    fn read_mkv(bytes: Vec<u8>, duration: f64, rate: f64) -> Option<Vec<f64>> {
        matroska(&mut Cursor::new(bytes), Some(duration), Some(rate)).unwrap()
    }

    #[test]
    fn reads_matroska_cues() {
        let file = matroska_file(&[0, 2000], false);
        assert_eq!(read_mkv(file, 3.0, 24.0), Some(vec![0.0, 2.0]));
    }

    #[test]
    fn follows_a_second_seek_head_to_cues_at_the_end() {
        let file = matroska_file(&[0, 2000], true);
        assert_eq!(read_mkv(file, 3.0, 24.0), Some(vec![0.0, 2.0]));
    }

    #[test]
    fn distrusts_cues_on_frames_that_arent_keyframes() {
        // The block at 1 s isn't a keyframe.
        let file = matroska_file(&[0, 1000, 2000], false);
        assert_eq!(read_mkv(file, 3.0, 24.0), None);
    }

    #[test]
    fn distrusts_cues_on_every_frame() {
        // Two cues in two seconds of 1 fps video.
        let file = matroska_file(&[0, 2000], false);
        assert_eq!(read_mkv(file, 2.0, 1.0), None);
    }

    fn mp4_box(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = ((data.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend(kind);
        out.extend(data);
        out
    }

    fn full(kind: &[u8; 4], version: u8, rows: &[&[u32]]) -> Vec<u8> {
        let mut data = vec![version, 0, 0, 0];
        data.extend((rows.len() as u32).to_be_bytes());
        for row in rows {
            for v in *row {
                data.extend(v.to_be_bytes());
            }
        }
        mp4_box(kind, &data)
    }

    /// 25 fps at timescale 1000 with two B-frame delay, keyframes at samples
    /// 1 and 51, and an edit list taking out the delay.
    fn moov(with_stss: bool) -> Vec<u8> {
        let mut mdhd = vec![0u8; 12];
        mdhd.extend(1000u32.to_be_bytes());
        mdhd.extend([0u8; 8]);
        let mut hdlr = vec![0u8; 8];
        hdlr.extend(b"vide");
        let mut stbl = cat(&[
            full(b"stts", 0, &[&[100, 40]]),
            full(b"ctts", 0, &[&[100, 80]]),
        ]);
        if with_stss {
            stbl.extend(full(b"stss", 0, &[&[1], &[51]]));
        }
        let mut mvhd = vec![0u8; 12];
        mvhd.extend(1000u32.to_be_bytes());
        let trak = mp4_box(
            b"trak",
            &cat(&[
                mp4_box(b"edts", &full(b"elst", 0, &[&[4000, 80, 0x10000]])),
                mp4_box(
                    b"mdia",
                    &cat(&[
                        mp4_box(b"mdhd", &mdhd),
                        mp4_box(b"hdlr", &hdlr),
                        mp4_box(b"minf", &mp4_box(b"stbl", &stbl)),
                    ]),
                ),
            ]),
        );
        cat(&[mp4_box(b"mvhd", &mvhd), trak])
    }

    #[test]
    fn reads_mp4_sync_samples() {
        assert_eq!(mp4_keyframes(&moov(true)), Some(vec![0.0, 2.0]));
        assert_eq!(mp4_keyframes(&moov(false)).map(|t| t.len()), Some(100));
    }

    #[test]
    fn finds_moov_after_the_media() {
        let file = cat(&[
            mp4_box(b"ftyp", b"isom"),
            mp4_box(b"mdat", &[0; 100]),
            mp4_box(b"moov", &moov(true)),
        ]);
        assert_eq!(mp4(&mut Cursor::new(file)).unwrap(), Some(vec![0.0, 2.0]));
    }

    #[test]
    fn keeps_the_first_keyframe_after_each_second() {
        let times = [0.0, 0.5, 1.2, 1.9, 2.0, 2.001, 5.5, 5.9, 6.0];
        assert_eq!(thin(&times), vec![0, 1200, 2000, 5500, 6000]);
        assert_eq!(
            decode(&encode(&thin(&times))),
            vec![0.0, 1.2, 2.0, 5.5, 6.0]
        );
    }
}
