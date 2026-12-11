//! Puts copied video into a full-length playlist's segments
//! (`docs/streaming.md`). ffmpeg can only cut copied video at keyframes, and
//! its own muxers don't cut where the playlist says, least of all after a
//! restart. So ffmpeg writes the stream to stdout as fragmented MP4, a
//! fragment at each keyframe, and this puts each fragment into the segment
//! its first frame falls in.
//!
//! A segment is written once the next one starts, or ffmpeg finishes the
//! stream (its `mfra` box comes last), so a run that's stopped leaves no
//! half-made segment behind. Each file appears whole, by renaming.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use cabinet_core::hls::{self, Layout};
use cabinet_core::mp4::VideoTrack;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};

/// Keyframes are stored rounded down to the millisecond.
const SLACK: f64 = 0.002;
/// Largest box read into memory; fragments' `moof` boxes are a few KB.
const LARGEST_BOX: u64 = 16 << 20;

/// Where a run's fragments go.
pub struct Split {
    pub layout: Layout,
    /// The segment the run starts at. Fragments before it are dropped: ffmpeg
    /// is asked to start a little before it (`playback::hls_args`).
    pub first: usize,
    /// The file's start time, taken off the stream's timestamps.
    pub offset: f64,
}

/// A segment being written.
struct Part {
    k: usize,
    file: tokio::fs::File,
    temp: PathBuf,
}

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A file name in `dir` for writing `name` before it's whole.
fn temp_name(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!(
        "{name}.{}.part",
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Moves a written file into place. One already there is from an earlier
/// run, with the same frames.
async fn put(temp: &Path, path: &Path) {
    if tokio::fs::rename(temp, path).await.is_err() {
        let _ = tokio::fs::remove_file(temp).await;
    }
}

impl Part {
    async fn new(dir: &Path, k: usize) -> std::io::Result<Part> {
        let temp = temp_name(dir, &hls::segment_name(k));
        let file = tokio::fs::File::create(&temp).await?;
        Ok(Part { k, file, temp })
    }

    async fn finish(mut self, dir: &Path) -> std::io::Result<()> {
        self.file.flush().await?;
        drop(self.file);
        put(&self.temp, &dir.join(hls::segment_name(self.k))).await;
        Ok(())
    }

    async fn discard(self) {
        drop(self.file);
        let _ = tokio::fs::remove_file(&self.temp).await;
    }
}

/// A box's type, its header as read, and its contents' length. None at the
/// end of the stream.
async fn header(
    out: &mut (impl AsyncRead + Unpin),
) -> std::io::Result<Option<([u8; 4], Vec<u8>, u64)>> {
    let mut head = vec![0u8; 8];
    match out.read_exact(&mut head).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let kind: [u8; 4] = head[4..8].try_into().unwrap();
    let mut size = u32::from_be_bytes(head[..4].try_into().unwrap()) as u64;
    if size == 1 {
        let mut large = [0u8; 8];
        out.read_exact(&mut large).await?;
        head.extend(large);
        size = u64::from_be_bytes(large);
    }
    let length = size
        .checked_sub(head.len() as u64)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "bad box size"))?;
    Ok(Some((kind, head, length)))
}

async fn read_box(out: &mut (impl AsyncRead + Unpin), length: u64) -> std::io::Result<Vec<u8>> {
    if length > LARGEST_BOX {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "box too large",
        ));
    }
    let mut body = vec![0u8; length as usize];
    out.read_exact(&mut body).await?;
    Ok(body)
}

/// Reads ffmpeg's stream to its end, writing `init-{first}.mp4` and the
/// segments. `progress` hears how far into the file the stream has got, and
/// at the end whether it was finished.
pub async fn run(
    mut out: impl AsyncRead + Unpin,
    dir: PathBuf,
    split: Split,
    progress: impl Fn(f64, bool),
) {
    let mut part = None;
    let finished = match fragments(&mut out, &dir, &split, &mut part, &progress).await {
        Ok(finished) => finished,
        Err(e) => {
            tracing::warn!(error = %e, "couldn't split ffmpeg's stream into segments");
            false
        }
    };
    if let Some(part) = part {
        if finished {
            if let Err(e) = part.finish(&dir).await {
                tracing::warn!(error = %e, "couldn't write the last segment");
            }
        } else {
            part.discard().await;
        }
    }
    if finished {
        progress(split.layout.end(split.layout.len() - 1), true);
    }
}

/// Whether the stream was finished.
async fn fragments(
    out: &mut (impl AsyncRead + Unpin),
    dir: &Path,
    split: &Split,
    part: &mut Option<Part>,
    progress: &impl Fn(f64, bool),
) -> std::io::Result<bool> {
    let mut init = Vec::new();
    let mut track = None;
    let mut keep = false;
    let mut first_kept = true;
    while let Some((kind, head, length)) = header(out).await? {
        match &kind {
            b"ftyp" | b"moov" => {
                let body = read_box(out, length).await?;
                if &kind == b"moov" {
                    track = VideoTrack::from_moov(&body);
                }
                init.extend(head);
                init.extend(&body);
                if &kind == b"moov" {
                    let name = format!("init-{}.mp4", split.first);
                    let temp = temp_name(dir, &name);
                    tokio::fs::write(&temp, &init).await?;
                    put(&temp, &dir.join(name)).await;
                }
            }
            b"moof" => {
                let body = read_box(out, length).await?;
                // A fragment without video stays with the segment it's in.
                let start = track
                    .as_ref()
                    .and_then(|t: &VideoTrack| t.fragment_start(&body))
                    .map(|t| t - split.offset);
                if let Some(t) = start {
                    let run_start = split.layout.start(split.first);
                    keep = t + SLACK >= run_start;
                    if keep {
                        if first_kept && t > run_start + SLACK {
                            tracing::warn!(
                                expected = run_start,
                                got = t,
                                "ffmpeg's stream started past its first segment"
                            );
                        }
                        first_kept = false;
                        let k = split.layout.segment_at(t + SLACK);
                        if part.as_ref().map(|p| p.k) != Some(k) {
                            if let Some(done) = part.take() {
                                if k > done.k + 1 {
                                    tracing::warn!(
                                        from = done.k,
                                        to = k,
                                        "no keyframe where a segment starts"
                                    );
                                }
                                done.finish(dir).await?;
                            }
                            *part = Some(Part::new(dir, k).await?);
                        }
                        progress(t, false);
                    }
                }
                if let (true, Some(p)) = (keep, part.as_mut()) {
                    p.file.write_all(&head).await?;
                    p.file.write_all(&body).await?;
                }
            }
            b"mdat" if keep && part.is_some() => {
                let p = part.as_mut().unwrap();
                p.file.write_all(&head).await?;
                let copied = tokio::io::copy(&mut (&mut *out).take(length), &mut p.file).await?;
                if copied < length {
                    return Ok(false);
                }
            }
            // ffmpeg writes this last, when it finishes the stream.
            b"mfra" => {
                tokio::io::copy(&mut (&mut *out).take(length), &mut tokio::io::sink()).await?;
                return Ok(true);
            }
            _ => {
                tokio::io::copy(&mut (&mut *out).take(length), &mut tokio::io::sink()).await?;
            }
        }
    }
    Ok(false)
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

    /// An init segment with one video track (ID 1, 1000 ticks a second).
    fn init() -> Vec<u8> {
        let mut tkhd = vec![0u8; 12];
        tkhd.extend(1u32.to_be_bytes());
        let mut mdhd = vec![0u8; 12];
        mdhd.extend(1000u32.to_be_bytes());
        let mut hdlr = vec![0u8; 8];
        hdlr.extend(b"vide");
        let trak = mp4_box(
            b"trak",
            &[
                &mp4_box(b"tkhd", &[&tkhd]),
                &mp4_box(
                    b"mdia",
                    &[&mp4_box(b"mdhd", &[&mdhd]), &mp4_box(b"hdlr", &[&hdlr])],
                ),
            ],
        );
        [mp4_box(b"ftyp", &[b"iso5"]), mp4_box(b"moov", &[&trak])].concat()
    }

    /// A fragment starting `ms` in, its media a byte saying which it is.
    fn fragment(ms: u32) -> Vec<u8> {
        let mut tfhd = vec![0, 0x02, 0, 0];
        tfhd.extend(1u32.to_be_bytes());
        let mut tfdt = vec![0, 0, 0, 0];
        tfdt.extend(ms.to_be_bytes());
        let trun = [0u8, 0, 0, 0, 0, 0, 0, 1];
        let traf = mp4_box(
            b"traf",
            &[
                &mp4_box(b"tfhd", &[&tfhd]),
                &mp4_box(b"tfdt", &[&tfdt]),
                &mp4_box(b"trun", &[&trun]),
            ],
        );
        [
            mp4_box(b"moof", &[&traf]),
            mp4_box(b"mdat", &[&[(ms / 1000) as u8]]),
        ]
        .concat()
    }

    /// Splits a stream of fragments at `times` (ms), finished or not, for a
    /// run starting at segment `first`: the segments written, and the
    /// fragment times in each.
    async fn split(times: &[u32], finished: bool, first: usize) -> Vec<(usize, Vec<u8>)> {
        let dir = tempfile::tempdir().unwrap();
        let mut stream = init();
        for t in times {
            stream.extend(fragment(*t));
        }
        if finished {
            stream.extend(mp4_box(b"mfra", &[&[0; 8]]));
        }
        // Keyframes every second: segments from 0, 1, 2, 3, 4, 8 and 12 s.
        let keyframes: Vec<f64> = (0..16).map(f64::from).collect();
        let layout = Layout::from_keyframes(&keyframes, 15.5).unwrap();
        let split = Split {
            layout,
            first,
            offset: 0.0,
        };
        run(&stream[..], dir.path().to_path_buf(), split, |_, _| ()).await;
        assert!(dir.path().join(format!("init-{first}.mp4")).exists());
        let mut out = Vec::new();
        for k in 0..8 {
            if let Ok(bytes) = std::fs::read(dir.path().join(hls::segment_name(k))) {
                // The media bytes, one per fragment.
                let media = cabinet_core::mp4::boxes(&bytes)
                    .into_iter()
                    .filter(|(kind, _)| kind == b"mdat")
                    .map(|(_, data)| data[0])
                    .collect();
                out.push((k, media));
            }
        }
        let leftovers = std::fs::read_dir(dir.path())
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".part")
            })
            .count();
        assert_eq!(leftovers, 0);
        out
    }

    #[tokio::test]
    async fn groups_fragments_into_segments() {
        let times: Vec<u32> = (0..16).map(|s| s * 1000).collect();
        let segments = split(&times, true, 0).await;
        assert_eq!(
            segments,
            vec![
                (0, vec![0]),
                (1, vec![1]),
                (2, vec![2]),
                (3, vec![3]),
                (4, vec![4, 5, 6, 7]),
                (5, vec![8, 9, 10, 11]),
                (6, vec![12, 13, 14, 15]),
            ]
        );
    }

    #[tokio::test]
    async fn drops_what_comes_before_the_run_and_what_a_stop_cut_short() {
        // Started at segment 5 (8 s), from a keyframe a little before; stopped
        // partway through segment 6.
        let times: Vec<u32> = (6..14).map(|s| s * 1000).collect();
        let segments = split(&times, false, 5).await;
        assert_eq!(segments, vec![(5, vec![8, 9, 10, 11])]);
    }
}
