//! Reading MP4 boxes: the keyframe index of an MP4 file, and the init segment
//! and fragments ffmpeg writes for a stream.

/// The boxes in `data`: type and contents. Stops at one that doesn't fit.
pub fn boxes(mut data: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    while data.len() >= 8 {
        let mut size = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = data[4..8].try_into().unwrap();
        let mut header = 8;
        if size == 1 && data.len() >= 16 {
            size = u64::from_be_bytes(data[8..16].try_into().unwrap()) as usize;
            header = 16;
        } else if size == 0 {
            size = data.len();
        }
        if size < header || size > data.len() {
            break;
        }
        out.push((kind, &data[header..size]));
        data = &data[size..];
    }
    out
}

/// The contents of the first box along `path`.
pub fn child<'a>(data: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    let (first, rest) = path.split_first()?;
    let (_, body) = boxes(data).into_iter().find(|(k, _)| k == *first)?;
    if rest.is_empty() {
        Some(body)
    } else {
        child(body, rest)
    }
}

pub fn be32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

pub fn be64(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(data.get(at..at + 8)?.try_into().ok()?))
}

/// A full box's version, and its `count`-long table of `width`-byte rows.
pub fn table(data: &[u8], width: usize) -> Option<(u8, Vec<&[u8]>)> {
    let count = be32(data, 4)? as usize;
    let rows = data.get(8..8 + count.checked_mul(width)?)?;
    Some((*data.first()?, rows.chunks_exact(width).collect()))
}

/// A version 0 or 1 full box's timescale, after its two dates (`mvhd`, `mdhd`).
fn timescale(data: &[u8]) -> Option<u32> {
    match data.first()? {
        1 => be32(data, 20),
        _ => be32(data, 12),
    }
}

/// The first video track (`trak`) in a `moov` box's contents.
pub fn video_trak(moov: &[u8]) -> Option<&[u8]> {
    boxes(moov)
        .into_iter()
        .filter(|(k, _)| k == b"trak")
        .map(|(_, t)| t)
        .find(|t| child(t, &[b"mdia", b"hdlr"]).and_then(|h| h.get(8..12)) == Some(b"vide"))
}

/// The edit list's start: the media time presentation begins at (where
/// B-frame delay is taken out), and how long empty edits before it delay
/// the track, in seconds.
pub fn edit_start(trak: &[u8], movie_scale: Option<u32>) -> Option<(i64, f64)> {
    let Some(elst) = child(trak, &[b"edts", b"elst"]) else {
        return Some((0, 0.0));
    };
    let version = *elst.first()?;
    let (_, edits) = table(
        elst,
        if version == 1 {
            20
        } else {
            12
        },
    )?;
    let mut delay = 0.0;
    for edit in edits {
        let (duration, media_time) = if version == 1 {
            (be64(edit, 0)? as f64, be64(edit, 8)? as i64)
        } else {
            (be32(edit, 0)? as f64, be32(edit, 4)? as i32 as i64)
        };
        if media_time == -1 {
            delay += duration / movie_scale.unwrap_or(1).max(1) as f64;
        } else {
            return Some((media_time, delay));
        }
    }
    Some((0, delay))
}

/// The video track of an init segment ffmpeg wrote: enough to time its
/// fragments.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoTrack {
    pub id: u32,
    pub timescale: u32,
    /// The edit list's media time, taken off every presentation time.
    pub shift: i64,
}

impl VideoTrack {
    /// From the contents of a `moov` box.
    pub fn from_moov(moov: &[u8]) -> Option<VideoTrack> {
        let trak = video_trak(moov)?;
        let tkhd = child(trak, &[b"tkhd"])?;
        let id = match tkhd.first()? {
            1 => be32(tkhd, 20)?,
            _ => be32(tkhd, 12)?,
        };
        let timescale = timescale(child(trak, &[b"mdia", b"mdhd"])?)?.max(1);
        let (shift, _) = edit_start(trak, None)?;
        Some(VideoTrack {
            id,
            timescale,
            shift,
        })
    }

    /// When a fragment's first video frame is shown, in seconds on the
    /// stream's timeline, from the contents of its `moof` box. None for a
    /// fragment without video.
    pub fn fragment_start(&self, moof: &[u8]) -> Option<f64> {
        let traf = boxes(moof)
            .into_iter()
            .filter(|(k, _)| k == b"traf")
            .map(|(_, t)| t)
            .find(|t| child(t, &[b"tfhd"]).and_then(|h| be32(h, 4)) == Some(self.id))?;
        let tfdt = child(traf, &[b"tfdt"])?;
        let decode = match tfdt.first()? {
            1 => be64(tfdt, 4)? as i64,
            _ => be32(tfdt, 4)? as i64,
        };
        // The first sample's composition offset, if the run lists them.
        let trun = child(traf, &[b"trun"])?;
        let flags = be32(trun, 0)? & 0xFF_FFFF;
        let mut at = 8;
        for (flag, size) in [(0x1, 4), (0x4, 4), (0x100, 4), (0x200, 4), (0x400, 4)] {
            if flags & flag != 0 {
                at += size;
            }
        }
        let offset = if flags & 0x800 != 0 {
            be32(trun, at)? as i32 as i64
        } else {
            0
        };
        Some((decode + offset - self.shift) as f64 / self.timescale as f64)
    }
}

/// The video's `CODECS` name and size, from an init segment's sample
/// description: H.264 (`avc1.PPCCLL`), HEVC (`hvc1.…`) or AV1 (`av01.…`).
pub fn video_codec(init: &[u8]) -> Option<(String, Option<(u16, u16)>)> {
    let moov = child(init, &[b"moov"])?;
    let (kind, entry) = sample_entry(video_trak(moov)?)?;
    // A visual sample entry's fields before its own boxes: 78 bytes, the
    // size at 24.
    let w = u16::from_be_bytes(entry.get(24..26)?.try_into().ok()?);
    let h = u16::from_be_bytes(entry.get(26..28)?.try_into().ok()?);
    let size = (w > 0 && h > 0).then_some((w, h));
    let configs = entry.get(78..)?;
    let name = std::str::from_utf8(&kind).ok()?;
    let codec = match &kind {
        b"avc1" | b"avc3" => {
            let c = child(configs, &[b"avcC"])?;
            format!("{name}.{:02x}{:02x}{:02x}", c.get(1)?, c.get(2)?, c.get(3)?)
        }
        b"hvc1" | b"hev1" => hevc_codec(name, child(configs, &[b"hvcC"])?)?,
        b"av01" => av1_codec(child(configs, &[b"av1C"])?)?,
        _ => return None,
    };
    Some((codec, size))
}

/// A track's first sample description: its type (`avc1`, `hvc1`, …) and
/// contents.
pub fn sample_entry(trak: &[u8]) -> Option<([u8; 4], &[u8])> {
    let stsd = child(trak, &[b"mdia", b"minf", b"stbl", b"stsd"])?;
    // A full box with an entry count, then the entries.
    boxes(stsd.get(8..)?).first().copied()
}

/// A video sample entry's own boxes (`avcC`, `hvcC`, …), after its fields.
pub fn sample_configs(entry: &[u8]) -> Option<&[u8]> {
    entry.get(78..)
}

/// More samples than any real file has: 46 hours at 60 frames a second. Tables
/// can give a count without listing the samples, so a damaged one could ask for
/// gigabytes of memory.
pub const MAX_SAMPLES: usize = 10_000_000;

/// Where each sample of a track is in the file, and its size, from its
/// sample table (`stbl`): sizes from `stsz`, chunks from `stsc` and their
/// offsets from `stco` or `co64`.
pub fn sample_ranges(stbl: &[u8]) -> Option<Vec<(u64, u32)>> {
    let stsz = child(stbl, &[b"stsz"])?;
    let fixed = be32(stsz, 4)?;
    let count = Some(be32(stsz, 8)? as usize).filter(|n| *n <= MAX_SAMPLES)?;
    let sizes: Vec<u32> = if fixed != 0 {
        vec![fixed; count]
    } else {
        let rows = stsz.get(12..12 + count.checked_mul(4)?)?;
        rows.chunks_exact(4)
            .map(|r| u32::from_be_bytes(r.try_into().unwrap()))
            .collect()
    };
    let chunks: Vec<u64> =
        if let Some((_, rows)) = child(stbl, &[b"stco"]).and_then(|b| table(b, 4)) {
            rows.iter()
                .map(|r| be32(r, 0).unwrap_or(0) as u64)
                .collect()
        } else {
            let (_, rows) = table(child(stbl, &[b"co64"])?, 8)?;
            rows.iter().map(|r| be64(r, 0).unwrap_or(0)).collect()
        };
    // Runs of chunks with the same number of samples: (first chunk, samples).
    let (_, stsc) = table(child(stbl, &[b"stsc"])?, 12)?;
    let runs: Vec<(usize, u32)> = stsc
        .iter()
        .filter_map(|r| Some((be32(r, 0)? as usize, be32(r, 4)?)))
        .collect();
    let mut out = Vec::with_capacity(sizes.len());
    let mut sample = 0;
    for (i, run) in runs.iter().enumerate() {
        let last = runs
            .get(i + 1)
            .map_or(chunks.len(), |next| next.0.saturating_sub(1));
        for chunk in run.0.max(1)..=last {
            let mut at = *chunks.get(chunk - 1)?;
            for _ in 0..run.1 {
                let size = *sizes.get(sample)?;
                out.push((at, size));
                at += size as u64;
                sample += 1;
            }
        }
    }
    Some(out)
}

/// `hvc1.<space><profile>.<compatibility>.<tier><level>.<constraints>`, as
/// ISO/IEC 14496-15 annex E spells it: the compatibility flags in reverse bit
/// order, and the constraint bytes without trailing zeros.
fn hevc_codec(name: &str, c: &[u8]) -> Option<String> {
    let byte = *c.get(1)?;
    let space = ["", "A", "B", "C"][(byte >> 6) as usize];
    let tier = if byte & 0x20 != 0 {
        'H'
    } else {
        'L'
    };
    let profile = byte & 0x1F;
    let compatibility = be32(c, 2)?.reverse_bits();
    let constraints = c.get(6..12)?;
    let used = constraints
        .iter()
        .rposition(|b| *b != 0)
        .map_or(0, |i| i + 1);
    let level = c.get(12)?;
    let mut out = format!("{name}.{space}{profile}.{compatibility:X}.{tier}{level}");
    for b in &constraints[..used] {
        out.push_str(&format!(".{b:X}"));
    }
    Some(out)
}

/// `av01.<profile>.<level><tier>.<bit depth>`.
fn av1_codec(c: &[u8]) -> Option<String> {
    let (a, b) = (*c.get(1)?, *c.get(2)?);
    let profile = a >> 5;
    let level = a & 0x1F;
    let tier = if b & 0x80 != 0 {
        'H'
    } else {
        'M'
    };
    let depth = match (b & 0x40 != 0, b & 0x20 != 0) {
        (true, true) => 12,
        (true, false) => 10,
        _ => 8,
    };
    Some(format!("av01.{profile}.{level:02}{tier}.{depth:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mp4_box(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
        let data = parts.concat();
        let mut out = ((data.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend(kind);
        out.extend(data);
        out
    }

    /// An init segment with an audio track, then a video one described by
    /// `entry` (its type and contents).
    fn init(kind: &[u8; 4], entry: &[u8]) -> Vec<u8> {
        let trak = |handler: &[u8; 4], id: u32, sample: Vec<u8>| {
            let mut tkhd = vec![0u8; 12];
            tkhd.extend(id.to_be_bytes());
            let mut mdhd = vec![0u8; 12];
            mdhd.extend(16000u32.to_be_bytes());
            let mut hdlr = vec![0u8; 8];
            hdlr.extend(handler);
            let stsd = mp4_box(b"stsd", &[&[0, 0, 0, 0, 0, 0, 0, 1], &sample]);
            let stbl = mp4_box(b"stbl", &[&stsd]);
            let elst = mp4_box(
                b"elst",
                &[
                    &[0, 0, 0, 0, 0, 0, 0, 1],
                    &[0; 4],
                    &1328u32.to_be_bytes(),
                    &[0, 1, 0, 0],
                ],
            );
            mp4_box(
                b"trak",
                &[
                    &mp4_box(b"tkhd", &[&tkhd]),
                    &mp4_box(b"edts", &[&elst]),
                    &mp4_box(
                        b"mdia",
                        &[
                            &mp4_box(b"mdhd", &[&mdhd]),
                            &mp4_box(b"hdlr", &[&hdlr]),
                            &mp4_box(b"minf", &[&stbl]),
                        ],
                    ),
                ],
            )
        };
        let moov = mp4_box(
            b"moov",
            &[
                &trak(b"soun", 2, mp4_box(b"mp4a", &[&[0; 28]])),
                &trak(b"vide", 1, mp4_box(kind, &[entry])),
            ],
        );
        [mp4_box(b"ftyp", &[b"iso5avc1"]), moov].concat()
    }

    /// A visual sample entry's fields, 1920×800, then `configs`.
    fn visual(configs: &[u8]) -> Vec<u8> {
        let mut entry = vec![0u8; 24];
        entry.extend(1920u16.to_be_bytes());
        entry.extend(800u16.to_be_bytes());
        entry.extend([0u8; 50]);
        entry.extend(configs);
        entry
    }

    #[test]
    fn reads_the_video_in_an_init_segment() {
        let avc = init(
            b"avc1",
            &visual(&mp4_box(b"avcC", &[&[1, 0x64, 0, 0x28, 0xff]])),
        );
        assert_eq!(
            video_codec(&avc),
            Some(("avc1.640028".into(), Some((1920, 800))))
        );
        let hvcc = [1, 0x02, 0x20, 0, 0, 0, 0x90, 0, 0, 0, 0, 0, 150];
        let hevc = init(b"hvc1", &visual(&mp4_box(b"hvcC", &[&hvcc])));
        assert_eq!(video_codec(&hevc).unwrap().0, "hvc1.2.4.L150.90");
        assert_eq!(video_codec(b"nothing here"), None);

        let moov = child(&avc, &[b"moov"]).unwrap();
        let track = VideoTrack::from_moov(moov).unwrap();
        assert_eq!(
            track,
            VideoTrack {
                id: 1,
                timescale: 16000,
                shift: 1328
            }
        );
    }

    #[test]
    fn times_a_fragment() {
        let track = VideoTrack {
            id: 1,
            timescale: 16000,
            shift: 1328,
        };
        let traf = |id: u32, decode: u64, offset: u32| {
            let mut tfhd = vec![0, 0x02, 0, 0];
            tfhd.extend(id.to_be_bytes());
            let mut tfdt = vec![1, 0, 0, 0];
            tfdt.extend(decode.to_be_bytes());
            // Data offset, then each sample's duration, size, flags and offset.
            let mut trun = vec![0, 0, 0x0F, 0x01];
            trun.extend(1u32.to_be_bytes());
            trun.extend([0u8; 4 + 12]);
            trun.extend(offset.to_be_bytes());
            mp4_box(
                b"traf",
                &[
                    &mp4_box(b"tfhd", &[&tfhd]),
                    &mp4_box(b"tfdt", &[&tfdt]),
                    &mp4_box(b"trun", &[&trun]),
                ],
            )
        };
        // Audio first, then video: 37.537 s decoded, shown 1336 ticks later.
        let moof = [traf(2, 0, 0), traf(1, 600_592, 1336)].concat();
        let start = track.fragment_start(&moof).unwrap();
        assert!((start - 37.5375).abs() < 1e-9, "{start}");
        assert_eq!(track.fragment_start(&traf(2, 0, 0)), None);
    }

    #[test]
    fn names_hevc_and_av1() {
        // Main 10, level 5.0 (150), as x265 writes it.
        let hvcc = [1, 0x02, 0x20, 0, 0, 0, 0x90, 0, 0, 0, 0, 0, 150];
        assert_eq!(
            hevc_codec("hvc1", &hvcc).as_deref(),
            Some("hvc1.2.4.L150.90")
        );
        // Main profile, level 4.0 (8), 10-bit.
        assert_eq!(
            av1_codec(&[0x81, 0x08, 0x4C]).as_deref(),
            Some("av01.0.08M.10")
        );
    }
}
