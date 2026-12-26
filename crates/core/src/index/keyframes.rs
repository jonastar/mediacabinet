//! Where a file's video can be cut without encoding it: its keyframes, read
//! from the container's own index at scan time (`docs/streaming.md`). MKV
//! lists them in its Cues and MP4 in its `stss` box, so this reads a few KB
//! rather than the whole file. Files without either (TS, fragmented MP4) get
//! no list.
//!
//! It also looks inside a sample of the keyframes for their picture type, to
//! tell open-GOP video: HEVC whose keyframes are CRA rather than IDR frames,
//! and H.264 whose keyframes aren't IDR. Some players can't start playing at
//! those (`docs/streaming.md`, Open GOP).

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use crate::mp4::{self, be32, child, table};

/// Cues this many times as dense as the frames, or more, list frames rather
/// than keyframes (Jellyfin #18644): one every second frame is already absurd.
const MOST_CUES_PER_FRAME: f64 = 0.5;
/// Keyframes looked at, spread through the file: each cue's block must be a
/// keyframe, and its picture type says whether the video is open GOP. Most
/// open-GOP HEVC has CRA keyframes almost throughout. A file with one listed
/// keyframe in 11 not IDR is missed about once in 20.
const KEYFRAMES_CHECKED: usize = 32;
/// The most of a keyframe read for its picture type, from an MP4.
const FRAME_READ: u32 = 64 << 10;
/// Cues checked for pointing at keyframes even once the file is known to be
/// open GOP.
const CUES_TRUSTED: usize = 8;
/// Largest `moov` read; a feature film's is a few MB.
const LARGEST_MOOV: u64 = 64 << 20;

/// What the scan stores about a file's keyframes.
#[derive(Debug, Clone, PartialEq)]
pub struct Index {
    /// In milliseconds on the file's own timeline, rounded down, keeping only
    /// the first at or after each whole second: segments are cut at whole
    /// seconds, so the rest would never be used.
    pub times: Vec<u32>,
    /// Some keyframes aren't IDR frames. Also set for H.264 and HEVC whose
    /// keyframes couldn't be looked into.
    pub open_gop: bool,
}

/// The video's keyframes; none when the file has no index to read, or one
/// that can't be trusted.
pub fn read(path: &Path, duration: Option<f64>, frame_rate: Option<f64>) -> Option<Index> {
    match read_times(path, duration, frame_rate) {
        Ok(Some((times, open_gop))) => Some(Index {
            times: thin(&times),
            open_gop,
        }),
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
) -> io::Result<Option<(Vec<f64>, bool)>> {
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
    Ok(times.filter(|(t, _)| !t.is_empty()))
}

/// Milliseconds, sorted, the first at or after each whole second.
pub(crate) fn thin(times: &[f64]) -> Vec<u32> {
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

/// How a codec's keyframes are told apart.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pictures {
    /// NAL units, each after its length in this many bytes.
    H264(usize),
    Hevc(usize),
    /// Every keyframe starts afresh (AV1, VP9).
    Fresh,
    /// Nothing known; not taken as open GOP.
    Other,
}

impl Pictures {
    /// From an `avcC` or `hvcC` record, which give the length size.
    fn from_config(hevc: bool, config: &[u8]) -> Pictures {
        let at = if hevc {
            21
        } else {
            4
        };
        match config.get(at) {
            Some(b) if hevc => Pictures::Hevc((b & 3) as usize + 1),
            Some(b) => Pictures::H264((b & 3) as usize + 1),
            // Without the record, the pictures can't be looked into.
            None if hevc => Pictures::Hevc(0),
            None => Pictures::H264(0),
        }
    }

    /// Whether this keyframe is an IDR frame: the first picture in it is
    /// IDR, rather than a CRA, a BLA or (in H.264) a plain I-slice. None when
    /// it can't be told.
    fn idr(self, frame: &[u8]) -> Option<bool> {
        let (hevc, length) = match self {
            Pictures::H264(n) => (false, n),
            Pictures::Hevc(n) => (true, n),
            Pictures::Fresh | Pictures::Other => return Some(true),
        };
        if length == 0 {
            return None;
        }
        let mut at = 0;
        while at + length < frame.len() {
            let size = frame[at..at + length]
                .iter()
                .fold(0usize, |n, b| n << 8 | *b as usize);
            let header = frame[at + length];
            at += length + size;
            if hevc {
                match (header >> 1) & 0x3F {
                    19 | 20 => return Some(true),
                    // Pictures: BLA, CRA, and the rest.
                    0..=31 => return Some(false),
                    // Parameter sets, SEI and the like.
                    _ => {}
                }
            } else {
                match header & 0x1F {
                    5 => return Some(true),
                    1..=4 => return Some(false),
                    _ => {}
                }
            }
        }
        None
    }

    /// Whether the keyframes looked at say open GOP.
    fn open_gop(self, idr: &[Option<bool>]) -> bool {
        match self {
            Pictures::H264(_) | Pictures::Hevc(_) => {
                idr.contains(&Some(false)) || idr.iter().all(Option::is_none)
            }
            Pictures::Fresh | Pictures::Other => false,
        }
    }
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
const CODEC_ID: u32 = 0x86;
const CODEC_PRIVATE: u32 = 0x63A2;
const CONTENT_ENCODINGS: u32 = 0x6D80;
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

/// What a Matroska video track's CodecID and CodecPrivate say about its
/// keyframes. Compressed blocks (header stripping) can't be looked into.
fn matroska_pictures(fields: &[(u32, &[u8])]) -> Pictures {
    let get = |id| fields.iter().find(|f| f.0 == id).map(|f| f.1);
    let private = get(CODEC_PRIVATE).unwrap_or(&[]);
    let pictures = match get(CODEC_ID).unwrap_or(&[]) {
        b"V_MPEG4/ISO/AVC" => Pictures::from_config(false, private),
        b"V_MPEGH/ISO/HEVC" => Pictures::from_config(true, private),
        b"V_AV1" | b"V_VP9" => Pictures::Fresh,
        _ => Pictures::Other,
    };
    match (pictures, get(CONTENT_ENCODINGS).is_some()) {
        (Pictures::H264(_), true) => Pictures::H264(0),
        (Pictures::Hevc(_), true) => Pictures::Hevc(0),
        _ => pictures,
    }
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
) -> io::Result<Option<(Vec<f64>, bool)>> {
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
    let mut pictures = Pictures::Other;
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
                    let video = children(&data)
                        .into_iter()
                        .filter(|c| c.0 == TRACK_ENTRY)
                        .map(|(_, entry)| children(entry))
                        .find(|fields| {
                            fields.iter().any(|(i, d)| *i == TRACK_TYPE && uint(d) == 1)
                        });
                    if let Some(fields) = video {
                        video_track = fields
                            .iter()
                            .find(|(i, _)| *i == TRACK_NUMBER)
                            .map(|f| uint(f.1));
                        pictures = matroska_pictures(&fields);
                    }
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
    let step = (cues.len() / KEYFRAMES_CHECKED).max(1);
    let mut idr = Vec::new();
    for cue in cues.iter().step_by(step).take(KEYFRAMES_CHECKED) {
        let time = (cue.seconds * 1e9 / scale as f64).round() as i64;
        let Some(frame) = keyframe(r, cue, track, time)? else {
            tracing::debug!(seconds = cue.seconds, "a cue isn't on a keyframe");
            return Ok(None);
        };
        idr.push(pictures.idr(&frame));
        // One open keyframe settles it, once the first few cues are checked.
        if idr.len() >= CUES_TRUSTED && idr.contains(&Some(false)) {
            break;
        }
    }
    let times = cues.iter().map(|c| c.seconds).collect();
    Ok(Some((times, pictures.open_gop(&idr))))
}

/// The cue's block's frame, if it's the track's keyframe at `time` (in the
/// file's timestamp units). Empty for a laced block, which isn't looked into.
fn keyframe(
    r: &mut (impl Read + Seek),
    cue: &Cue,
    track: u64,
    time: i64,
) -> io::Result<Option<Vec<u8>>> {
    r.seek(SeekFrom::Start(cue.cluster))?;
    let (id, size) = header(r)?;
    if id != CLUSTER {
        return Ok(None);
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
                    return Ok(None);
                }
                let key = if simple {
                    b[2] & 0x80 != 0
                } else {
                    !children(&data).iter().any(|c| c.0 == REFERENCE_BLOCK)
                };
                let laced = b[2] & 0x06 != 0;
                return Ok(key.then(|| {
                    if laced {
                        Vec::new()
                    } else {
                        b[3..].to_vec()
                    }
                }));
            }
            CLUSTER => break,
            _ => {
                r.seek(SeekFrom::Current(size as i64))?;
            }
        }
    }
    Ok(None)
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

fn mp4(r: &mut (impl Read + Seek)) -> io::Result<Option<(Vec<f64>, bool)>> {
    let Some(moov) = find_moov(r)? else {
        return Ok(None);
    };
    let Some((times, samples)) = mp4_keyframes(&moov) else {
        return Ok(None);
    };
    let trak = mp4::video_trak(&moov);
    let pictures = trak
        .and_then(mp4::sample_entry)
        .map_or(Pictures::Other, |(kind, entry)| {
            let configs = mp4::sample_configs(entry).unwrap_or(&[]);
            match &kind {
                b"avc1" | b"avc3" => {
                    Pictures::from_config(false, child(configs, &[b"avcC"]).unwrap_or(&[]))
                }
                b"hvc1" | b"hev1" => {
                    Pictures::from_config(true, child(configs, &[b"hvcC"]).unwrap_or(&[]))
                }
                b"av01" | b"vp09" => Pictures::Fresh,
                _ => Pictures::Other,
            }
        });
    let ranges = trak
        .and_then(|t| child(t, &[b"mdia", b"minf", b"stbl"]))
        .and_then(mp4::sample_ranges)
        .unwrap_or_default();
    let step = (samples.len() / KEYFRAMES_CHECKED).max(1);
    let mut idr = Vec::new();
    for sample in samples.iter().step_by(step).take(KEYFRAMES_CHECKED) {
        let Some(&(at, size)) = ranges.get(*sample) else {
            idr.push(None);
            continue;
        };
        let mut frame = vec![0; size.min(FRAME_READ) as usize];
        // A sample table pointing past the end loses the frame, not the list.
        if r.seek(SeekFrom::Start(at)).is_err() || r.read_exact(&mut frame).is_err() {
            idr.push(None);
            continue;
        }
        idr.push(pictures.idr(&frame));
        if idr.last() == Some(&Some(false)) {
            break;
        }
    }
    Ok(Some((times, pictures.open_gop(&idr))))
}

/// The keyframes' presentation times, and their sample numbers (from 0).
fn mp4_keyframes(moov: &[u8]) -> Option<(Vec<f64>, Vec<usize>)> {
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
        let (count, delta) = (be32(row, 0)? as usize, be32(row, 4)? as i64);
        if count > mp4::MAX_SAMPLES - dts.len() {
            return None;
        }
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
            let end = offsets.len().min(i + count as usize);
            offsets[i..end].fill(offset);
            i = end;
        }
    }
    let (shift, delay) = mp4::edit_start(trak, movie_scale)?;
    let pts = |i: usize| (dts[i] + offsets[i] - shift) as f64 / scale + delay;

    let samples: Vec<usize> = match child(stbl, &[b"stss"]).and_then(|s| table(s, 4)) {
        Some((_, rows)) => rows
            .into_iter()
            .filter_map(|row| be32(row, 0))
            .filter_map(|n| (n as usize).checked_sub(1).filter(|i| *i < dts.len()))
            .collect(),
        // No table: every sample is a keyframe.
        None => (0..dts.len()).collect(),
    };
    Some((samples.iter().map(|i| pts(*i)).collect(), samples))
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

    /// A Matroska file: an H.264 video track (2) and an audio track (1), a
    /// cluster with a keyframe at 0 and 2 s and an inter frame at 1 s, and
    /// Cues on `cue_times` (milliseconds), all pointing at the cluster. Cues
    /// go at the end behind a second SeekHead when `at_end`. The keyframes
    /// are an SEI, then a picture of NAL type `picture` (5 for IDR).
    fn matroska_file(cue_times: &[u64], at_end: bool, picture: u8) -> Vec<u8> {
        let block = |track: u8, ms: i16, key: bool| {
            let mut b = vec![0x80 | track];
            b.extend(ms.to_be_bytes());
            b.push(if key {
                0x80
            } else {
                0
            });
            if key && track == 2 {
                b.extend([0, 0, 0, 2, 0x06, 0x05, 0, 0, 0, 2, 0x60 | picture, 0x88]);
            } else {
                b.extend([0u8; 4]);
            }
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
                    &cat(&[
                        num(TRACK_NUMBER, 2),
                        num(TRACK_TYPE, 1),
                        el(CODEC_ID, b"V_MPEG4/ISO/AVC"),
                        // avcC: four-byte lengths.
                        el(CODEC_PRIVATE, &[1, 0x64, 0, 0x28, 0xFF, 0xE0, 0]),
                    ]),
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

    const IDR: u8 = 5;

    fn read_mkv(bytes: Vec<u8>, duration: f64, rate: f64) -> Option<(Vec<f64>, bool)> {
        matroska(&mut Cursor::new(bytes), Some(duration), Some(rate)).unwrap()
    }

    #[test]
    fn reads_matroska_cues() {
        let file = matroska_file(&[0, 2000], false, IDR);
        assert_eq!(read_mkv(file, 3.0, 24.0), Some((vec![0.0, 2.0], false)));
    }

    #[test]
    fn follows_a_second_seek_head_to_cues_at_the_end() {
        let file = matroska_file(&[0, 2000], true, IDR);
        assert_eq!(read_mkv(file, 3.0, 24.0), Some((vec![0.0, 2.0], false)));
    }

    #[test]
    fn distrusts_cues_on_frames_that_arent_keyframes() {
        // The block at 1 s isn't a keyframe.
        let file = matroska_file(&[0, 1000, 2000], false, IDR);
        assert_eq!(read_mkv(file, 3.0, 24.0), None);
    }

    #[test]
    fn distrusts_cues_on_every_frame() {
        // Two cues in two seconds of 1 fps video.
        let file = matroska_file(&[0, 2000], false, IDR);
        assert_eq!(read_mkv(file, 2.0, 1.0), None);
    }

    #[test]
    fn finds_open_gop_keyframes_in_matroska() {
        // A keyframe that's a plain I-slice, not IDR.
        let file = matroska_file(&[0, 2000], false, 1);
        assert_eq!(read_mkv(file, 3.0, 24.0), Some((vec![0.0, 2.0], true)));
    }

    /// NAL units after two-byte lengths.
    fn nals(units: &[&[u8]]) -> Vec<u8> {
        units
            .iter()
            .flat_map(|u| [&(u.len() as u16).to_be_bytes()[..], u].concat())
            .collect()
    }

    #[test]
    fn tells_idr_keyframes_from_open_ones() {
        let h264 = Pictures::H264(2);
        assert_eq!(h264.idr(&nals(&[&[0x09, 0xF0], &[0x65, 0x88]])), Some(true));
        assert_eq!(
            h264.idr(&nals(&[&[0x06, 0x05], &[0x41, 0x9A]])),
            Some(false)
        );
        assert_eq!(h264.idr(&nals(&[&[0x06, 0x05]])), None);
        // HEVC: parameter sets (32–34) and SEI (39) first; 19 is IDR, 21 CRA.
        let hevc = Pictures::Hevc(2);
        let picture =
            |kind: u8| nals(&[&[32 << 1, 1], &[34 << 1, 1], &[39 << 1, 1], &[kind << 1, 1]]);
        assert_eq!(hevc.idr(&picture(19)), Some(true));
        assert_eq!(hevc.idr(&picture(21)), Some(false));
        // Cut off in the middle of a unit's length.
        assert_eq!(hevc.idr(&[0]), None);
        assert_eq!(Pictures::Hevc(0).idr(&picture(19)), None);
        assert_eq!(Pictures::Fresh.idr(&[]), Some(true));
    }

    #[test]
    fn a_few_open_keyframes_make_the_file_open_gop() {
        let hevc = Pictures::Hevc(4);
        assert!(!hevc.open_gop(&[Some(true), None, Some(true)]));
        assert!(hevc.open_gop(&[Some(true), Some(false), Some(true)]));
        // Nothing could be looked into: taken as open, to be safe.
        assert!(hevc.open_gop(&[None, None]));
        assert!(!Pictures::Other.open_gop(&[None]));
        assert!(!Pictures::Fresh.open_gop(&[]));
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

    /// Where [`moov`]'s samples are: after an `ftyp` and the `mdat` header.
    const SAMPLES_AT: u32 = 20;

    /// 25 fps H.264 at timescale 1000 with two B-frame delay, keyframes at
    /// samples 1 and 51, and an edit list taking out the delay. Its 100
    /// samples are 8 bytes each, one after another from `SAMPLES_AT`.
    fn moov(with_stss: bool) -> Vec<u8> {
        let mut mdhd = vec![0u8; 12];
        mdhd.extend(1000u32.to_be_bytes());
        mdhd.extend([0u8; 8]);
        let mut hdlr = vec![0u8; 8];
        hdlr.extend(b"vide");
        let mut stbl = cat(&[
            full(b"stts", 0, &[&[100, 40]]),
            full(b"ctts", 0, &[&[100, 80]]),
            mp4_box(
                b"stsd",
                &cat(&[
                    vec![0, 0, 0, 0, 0, 0, 0, 1],
                    mp4_box(
                        b"avc1",
                        &cat(&[
                            vec![0; 78],
                            mp4_box(b"avcC", &[1, 0x64, 0, 0x28, 0xFF, 0xE0, 0]),
                        ]),
                    ),
                ]),
            ),
            mp4_box(
                b"stsz",
                &cat(&[
                    vec![0; 4],
                    8u32.to_be_bytes().to_vec(),
                    100u32.to_be_bytes().to_vec(),
                ]),
            ),
            full(b"stsc", 0, &[&[1, 100, 1]]),
            full(b"stco", 0, &[&[SAMPLES_AT]]),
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
        assert_eq!(
            mp4_keyframes(&moov(true)),
            Some((vec![0.0, 2.0], vec![0, 50]))
        );
        assert_eq!(mp4_keyframes(&moov(false)).map(|t| t.0.len()), Some(100));
    }

    #[test]
    fn a_damaged_sample_count_is_refused() {
        // The first row's number of samples, for the times and their offsets.
        let damaged = |table: &[u8; 4]| {
            let mut moov = moov(true);
            let at = moov.windows(4).position(|w| w == table).unwrap() + 12;
            moov[at..at + 4].fill(0xFF);
            moov
        };
        assert_eq!(mp4_keyframes(&damaged(b"stts")), None);
        assert_eq!(
            mp4_keyframes(&damaged(b"ctts")),
            Some((vec![0.0, 2.0], vec![0, 50])),
            "offsets for more samples than there are"
        );
        let mut sizes = moov(true);
        let at = sizes.windows(4).position(|w| w == b"stsz").unwrap() + 12;
        sizes[at..at + 4].fill(0xFF);
        let stbl = child(
            mp4::video_trak(&sizes).unwrap(),
            &[b"mdia", b"minf", b"stbl"],
        );
        assert_eq!(mp4::sample_ranges(stbl.unwrap()), None);
    }

    /// [`moov`]'s file, its moov after the media, with the second keyframe
    /// of NAL type `picture`.
    fn mp4_file(picture: u8) -> Vec<u8> {
        let samples: Vec<u8> = (0..100)
            .flat_map(|i| {
                let kind = match i {
                    0 => IDR,
                    50 => picture,
                    _ => 1,
                };
                [0, 0, 0, 4, 0x60 | kind, 0x88, 0, 0]
            })
            .collect();
        let file = cat(&[
            mp4_box(b"ftyp", b"isom"),
            mp4_box(b"mdat", &samples),
            mp4_box(b"moov", &moov(true)),
        ]);
        assert_eq!(&file[SAMPLES_AT as usize - 4..SAMPLES_AT as usize], b"mdat");
        file
    }

    #[test]
    fn finds_moov_after_the_media() {
        let file = mp4_file(IDR);
        assert_eq!(
            mp4(&mut Cursor::new(file)).unwrap(),
            Some((vec![0.0, 2.0], false))
        );
    }

    #[test]
    fn finds_open_gop_keyframes_in_mp4() {
        let file = mp4_file(1);
        assert_eq!(
            mp4(&mut Cursor::new(file)).unwrap(),
            Some((vec![0.0, 2.0], true))
        );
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
