//! Full-length HLS playlists (`docs/streaming.md`): the server lists every
//! segment up front and ffmpeg only makes them. Segments are cut at the same
//! times in every ffmpeg run, so a run started partway in makes the segments
//! the playlist already lists: at fixed times for encoded video, and at the
//! first keyframe after each of those times for copied video.

use std::fmt::Write;

use crate::playback::{INITIAL_SEGMENT_SECONDS, SEGMENT_SECONDS};
use crate::scan::known_duration;

/// A last segment shorter than this is folded into the one before, in case
/// the file's duration runs a little past its last frame.
const SHORTEST_LAST: f64 = 0.5;

/// Where each segment of a stream starts, in seconds into the file. Encoded
/// video's are `INITIAL_SEGMENT_SECONDS` apart for the first `SEGMENT_SECONDS`,
/// then `SEGMENT_SECONDS` apart; copied video's are the first keyframe at or
/// after each of those times. The last segment ends at the file's end.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    starts: Vec<f64>,
    duration: f64,
}

/// The start of segment `k`, wherever the file ends.
pub fn boundary(k: usize) -> f64 {
    let (init, seg) = (INITIAL_SEGMENT_SECONDS as usize, SEGMENT_SECONDS as usize);
    let short = seg / init;
    if k < short {
        (k * init) as f64
    } else {
        (seg + (k - short) * seg) as f64
    }
}

impl Layout {
    /// None without a duration to lay out. One from before the probe checked
    /// them may be far too long, hence `known_duration`.
    pub fn new(duration: f64) -> Option<Layout> {
        let duration = known_duration(duration)?;
        let mut starts: Vec<f64> = (0..).map(boundary).take_while(|s| *s < duration).collect();
        if starts.len() > 1 && duration - starts[starts.len() - 1] < SHORTEST_LAST {
            starts.pop();
        }
        Some(Layout { starts, duration })
    }

    /// For copied video: cut at the first of `keyframes` (seconds into the
    /// file, in order) at or after each of encoded video's cuts. Keyframes
    /// are stored rounded down to the millisecond, hence the slack.
    pub fn from_keyframes(keyframes: &[f64], duration: f64) -> Option<Layout> {
        let duration = known_duration(duration)?;
        let mut starts = vec![0.0];
        let mut next = keyframes.iter().copied().peekable();
        for cut in (1..).map(boundary).take_while(|s| *s < duration) {
            while next.next_if(|t| *t < cut - 0.001).is_some() {}
            let Some(&t) = next.peek() else {
                break;
            };
            if t < duration && t > starts[starts.len() - 1] {
                starts.push(t);
            }
        }
        if starts.len() > 1 && duration - starts[starts.len() - 1] < SHORTEST_LAST {
            starts.pop();
        }
        Some(Layout { starts, duration })
    }

    pub fn len(&self) -> usize {
        self.starts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }

    pub fn start(&self, k: usize) -> f64 {
        self.starts[k.min(self.starts.len() - 1)]
    }

    pub fn end(&self, k: usize) -> f64 {
        self.starts.get(k + 1).copied().unwrap_or(self.duration)
    }

    /// The segment that plays `seconds` into the file.
    pub fn segment_at(&self, seconds: f64) -> usize {
        self.starts
            .partition_point(|s| *s <= seconds)
            .saturating_sub(1)
    }

    /// The media playlist: every segment, with the stream starting at `start`.
    /// `independent`: every segment starts on a frame that plays without earlier ones
    /// (false for copies of open-GOP video).
    pub fn media_playlist(&self, start: f64, independent: bool) -> String {
        let longest = (0..self.len())
            .map(|k| self.end(k) - self.start(k))
            .fold(0.0, f64::max);
        let mut out = String::new();
        out.push_str("#EXTM3U\n#EXT-X-VERSION:7\n");
        // Apple's rule: each duration, rounded to the nearest second, at most this.
        let _ = writeln!(
            out,
            "#EXT-X-TARGETDURATION:{}",
            longest.round().max(1.0) as u64
        );
        out.push_str("#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n");
        if independent {
            out.push_str("#EXT-X-INDEPENDENT-SEGMENTS\n");
        }
        if start > 0.0 {
            let _ = writeln!(out, "#EXT-X-START:TIME-OFFSET={start:.3},PRECISE=YES");
        }
        out.push_str("#EXT-X-MAP:URI=\"init.mp4\"\n");
        for k in 0..self.len() {
            let _ = writeln!(
                out,
                "#EXTINF:{:.6},\n{}",
                self.end(k) - self.start(k),
                segment_name(k)
            );
        }
        out.push_str("#EXT-X-ENDLIST\n");
        out
    }
}

/// The name of the chapter list beside the main playlist.
pub const CHAPTERS: &str = "chapters.json";

/// Chapters in Apple's JSON format for HLS ("Providing JavaScript Object
/// Notation (JSON) chapters"): numbered from 1, each with its start and
/// length, and its title when it has a name. The language isn't known, so
/// it's `und`.
pub fn apple_chapters(chapters: &[crate::playback::Chapter]) -> String {
    let list: Vec<serde_json::Value> = chapters
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut entry = serde_json::json!({
                "chapter": i + 1,
                "start-time": c.start_seconds,
                "duration": c.end_seconds - c.start_seconds,
            });
            if let Some(title) = &c.title {
                entry["titles"] = serde_json::json!([{ "language": "und", "title": title }]);
            }
            entry
        })
        .collect();
    serde_json::Value::Array(list).to_string()
}

/// ffmpeg's name for segment `k`.
pub fn segment_name(k: usize) -> String {
    format!("seg{k:05}.m4s")
}

/// The segment a file name stands for.
pub fn segment_number(name: &str) -> Option<usize> {
    let digits = name.strip_prefix("seg")?.strip_suffix(".m4s")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// What the main playlist says about its one variant.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    /// Peak bits per second.
    pub bandwidth: u64,
    /// `CODECS`: the video's, then the audio's.
    pub codecs: Vec<String>,
    pub resolution: Option<(u16, u16)>,
    pub frame_rate: Option<f64>,
    /// `SDR`, `PQ` or `HLG`.
    pub video_range: &'static str,
}

/// The main playlist: one variant, `media` (the media playlist's name).
/// `independent` as for [`Layout::media_playlist`]. With `chapters`, it
/// points at [`CHAPTERS`] beside it, for Apple's players.
pub fn main_playlist(
    variant: &Variant,
    start: f64,
    media: &str,
    independent: bool,
    chapters: bool,
) -> String {
    let mut out = String::from("#EXTM3U\n#EXT-X-VERSION:7\n");
    if independent {
        out.push_str("#EXT-X-INDEPENDENT-SEGMENTS\n");
    }
    if chapters {
        let _ = writeln!(
            out,
            "#EXT-X-SESSION-DATA:DATA-ID=\"com.apple.hls.chapters\",URI=\"{CHAPTERS}\""
        );
    }
    if start > 0.0 {
        let _ = writeln!(out, "#EXT-X-START:TIME-OFFSET={start:.3},PRECISE=YES");
    }
    let _ = write!(out, "#EXT-X-STREAM-INF:BANDWIDTH={}", variant.bandwidth);
    if !variant.codecs.is_empty() {
        let _ = write!(out, ",CODECS=\"{}\"", variant.codecs.join(","));
    }
    if let Some((w, h)) = variant.resolution {
        let _ = write!(out, ",RESOLUTION={w}x{h}");
    }
    if let Some(rate) = variant.frame_rate {
        let _ = write!(out, ",FRAME-RATE={rate:.3}");
    }
    let _ = writeln!(out, ",VIDEO-RANGE={}\n{media}", variant.video_range);
    out
}

/// The `CODECS` name of a copied or converted audio track, by ffprobe's codec
/// name. AAC is taken as AAC-LC, as nearly all of it is.
pub fn audio_codec(codec: &str) -> Option<&'static str> {
    Some(match codec {
        "aac" => "mp4a.40.2",
        "mp3" => "mp4a.40.34",
        "ac3" => "ac-3",
        "eac3" => "ec-3",
        "opus" => "Opus",
        "flac" => "fLaC",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lays_out_segments() {
        let layout = Layout::new(13.0).unwrap();
        let starts: Vec<f64> = (0..layout.len()).map(|k| layout.start(k)).collect();
        assert_eq!(starts, [0.0, 1.0, 2.0, 3.0, 4.0, 8.0, 12.0]);
        assert_eq!(layout.end(6), 13.0);
        assert_eq!(layout.segment_at(0.0), 0);
        assert_eq!(layout.segment_at(3.99), 3);
        assert_eq!(layout.segment_at(9.5), 5);
        assert_eq!(layout.segment_at(99.0), 6);

        // A sliver at the end goes into the segment before.
        let layout = Layout::new(12.2).unwrap();
        assert_eq!(layout.len(), 6);
        assert_eq!(layout.end(5), 12.2);

        // Shorter than the short segments.
        let layout = Layout::new(0.3).unwrap();
        assert_eq!((layout.len(), layout.end(0)), (1, 0.3));
        assert_eq!(Layout::new(0.0), None);
        assert_eq!(Layout::new(f64::NAN), None);
        // As a damaged file can claim.
        assert_eq!(Layout::new(5e10), None);
        assert_eq!(Layout::from_keyframes(&[0.0, 4.0], 5e10), None);
    }

    #[test]
    fn lays_out_segments_at_keyframes() {
        let keyframes = [0.0, 0.8, 2.5, 3.999, 7.2, 10.427, 19.269, 20.938, 21.3];
        let layout = Layout::from_keyframes(&keyframes, 21.5).unwrap();
        let starts: Vec<f64> = (0..layout.len()).map(|k| layout.start(k)).collect();
        // Cuts at 1, 2, 3, 4, 8, 12, 16 and 20 s: 3.999 counts as 4 (it was
        // rounded down), 7.2 isn't the first after any, and 21.3 is too close
        // to the end.
        assert_eq!(starts, vec![0.0, 2.5, 3.999, 10.427, 19.269, 20.938]);
        assert_eq!(layout.end(5), 21.5);
        // No keyframes after the start: one segment.
        assert_eq!(Layout::from_keyframes(&[0.0], 9.0).unwrap().len(), 1);
    }

    #[test]
    fn writes_the_media_playlist() {
        let text = Layout::new(10.5).unwrap().media_playlist(5.0, true);
        assert_eq!(
            text,
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:4\n#EXT-X-MEDIA-SEQUENCE:0\n\
             #EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n\
             #EXT-X-START:TIME-OFFSET=5.000,PRECISE=YES\n#EXT-X-MAP:URI=\"init.mp4\"\n\
             #EXTINF:1.000000,\nseg00000.m4s\n#EXTINF:1.000000,\nseg00001.m4s\n\
             #EXTINF:1.000000,\nseg00002.m4s\n#EXTINF:1.000000,\nseg00003.m4s\n\
             #EXTINF:4.000000,\nseg00004.m4s\n#EXTINF:2.500000,\nseg00005.m4s\n\
             #EXT-X-ENDLIST\n"
        );
        // From the start: no start offset.
        assert!(
            !Layout::new(10.5)
                .unwrap()
                .media_playlist(0.0, true)
                .contains("EXT-X-START")
        );
    }

    #[test]
    fn writes_the_main_playlist() {
        let variant = Variant {
            bandwidth: 8_192_000,
            codecs: vec!["avc1.640028".into(), "mp4a.40.2".into()],
            resolution: Some((1920, 800)),
            frame_rate: Some(24000.0 / 1001.0),
            video_range: "SDR",
        };
        assert_eq!(
            main_playlist(&variant, 61.5, "video.m3u8", true, false),
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n\
             #EXT-X-START:TIME-OFFSET=61.500,PRECISE=YES\n\
             #EXT-X-STREAM-INF:BANDWIDTH=8192000,CODECS=\"avc1.640028,mp4a.40.2\",RESOLUTION=1920x800,FRAME-RATE=23.976,VIDEO-RANGE=SDR\n\
             video.m3u8\n"
        );
    }

    #[test]
    fn points_apple_players_at_the_chapters() {
        let variant = Variant {
            bandwidth: 1,
            codecs: vec![],
            resolution: None,
            frame_rate: None,
            video_range: "SDR",
        };
        let text = main_playlist(&variant, 0.0, "video.m3u8", true, true);
        assert!(text.contains(
            "#EXT-X-SESSION-DATA:DATA-ID=\"com.apple.hls.chapters\",URI=\"chapters.json\"\n"
        ));
        let chapters = [
            crate::playback::Chapter {
                start_seconds: 0.0,
                end_seconds: 500.1,
                title: Some("Birth".into()),
            },
            crate::playback::Chapter {
                start_seconds: 500.1,
                end_seconds: 1200.5,
                title: None,
            },
        ];
        let json: serde_json::Value = serde_json::from_str(&apple_chapters(&chapters)).unwrap();
        assert_eq!(
            json,
            serde_json::json!([
                {"chapter": 1, "start-time": 0.0, "duration": 500.1,
                 "titles": [{"language": "und", "title": "Birth"}]},
                {"chapter": 2, "start-time": 500.1, "duration": 1200.5 - 500.1},
            ])
        );
    }

    #[test]
    fn segment_names() {
        assert_eq!(segment_name(12), "seg00012.m4s");
        assert_eq!(segment_number("seg00012.m4s"), Some(12));
        assert_eq!(segment_number("seg../x.m4s"), None);
        assert_eq!(segment_number("seg+1.m4s"), None);
        assert_eq!(segment_number("index.m3u8"), None);
    }
}
