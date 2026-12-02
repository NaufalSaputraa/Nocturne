use std::num::NonZero;
use std::time::Duration;

use rodio::{ChannelCount, SampleRate, Source};

/// Byte offset and remaining intra-segment seek duration resolved from an MP4 `sidx` box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentEntry {
    /// End byte of the MP4 `ftyp` + `moov` initialization header.
    pub head: usize,
    /// Byte offset where the target `moof`/`mdat` media segment begins.
    pub graft: usize,
    /// Duration to trim from the start of the decoded segment to reach the seek target.
    pub into: Duration,
}

#[derive(Clone, Copy, Debug)]
struct Segment {
    at: usize,
    start: Duration,
}

/// Segment byte-offset index parsed from a fragmented MP4 (`sidx`) header.
#[derive(Clone, Debug)]
pub struct Segments {
    head: usize,
    segments: Vec<Segment>,
}

impl Segments {
    /// Parses segment offsets from the front bytes of an fMP4 file (`ftyp` + `moov` + `sidx`).
    /// Returns `None` if no `sidx` precedes the first `moof`/`mdat` or the header is incomplete.
    pub fn read(data: &[u8]) -> Option<Self> {
        let mut at = 0usize;
        let mut head = None;
        while let Some((kind, body, end)) = next_box(data, at) {
            match &kind {
                b"moov" => head = Some(end),
                b"sidx" => return parse_sidx(body, end, head?),
                b"moof" | b"mdat" => return None,
                _ => {}
            }
            at = end;
        }
        None
    }

    /// Resolves the initialization header end and segment byte offset covering `at`.
    pub fn entry(&self, at: Duration) -> Option<SegmentEntry> {
        let found = self.segments.iter().rev().find(|seg| seg.start <= at)?;
        Some(SegmentEntry {
            head: self.head,
            graft: found.at,
            into: at.saturating_sub(found.start),
        })
    }

    /// Returns the number of indexed media segments.
    pub fn count(&self) -> usize {
        self.segments.len()
    }
}

/// Edit-list trim metadata parsed from an MP4 `moov/trak/edts/elst` box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mp4Trim {
    pub skip: Duration,
    pub take: Option<Duration>,
}

impl Mp4Trim {
    /// Extracts encoder priming (`skip`) and playable duration (`take`) from MP4 initialization bytes.
    pub fn from_mp4(data: &[u8]) -> Option<Self> {
        let moov = child_box(data, b"moov")?;
        let movie_scale = timescale(child_box(moov, b"mvhd")?)?;
        let trak = child_box(moov, b"trak")?;
        let mdia = child_box(trak, b"mdia")?;
        let media_scale = timescale(child_box(mdia, b"mdhd")?)?;
        let edts = child_box(trak, b"edts")?;
        let elst = child_box(edts, b"elst")?;
        let (segment_dur, media_time) = parse_elst(elst)?;

        Some(Self {
            skip: Duration::from_secs_f64(media_time as f64 / media_scale as f64),
            take: (segment_dur > 0)
                .then(|| Duration::from_secs_f64(segment_dur as f64 / movie_scale as f64)),
        })
    }
}

fn next_box(data: &[u8], at: usize) -> Option<([u8; 4], &[u8], usize)> {
    let size_u32 = u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?);
    let kind: [u8; 4] = data.get(at + 4..at + 8)?.try_into().ok()?;
    let (header, size_u64) = match size_u32 {
        1 => {
            let large = u64::from_be_bytes(data.get(at + 8..at + 16)?.try_into().ok()?);
            (16usize, large)
        }
        0 => (8usize, (data.len().saturating_sub(at)) as u64),
        other => (8usize, u64::from(other)),
    };
    let size = usize::try_from(size_u64).ok()?;
    if size < header {
        return None;
    }
    let end = at.checked_add(size)?;
    let body = data.get(at + header..end)?;
    Some((kind, body, end))
}

fn read_u32(buf: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        buf.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn read_u64(buf: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_be_bytes(
        buf.get(offset..offset + 8)?.try_into().ok()?,
    ))
}

fn parse_sidx(sidx: &[u8], sidx_end: usize, head: usize) -> Option<Segments> {
    let version = *sidx.first()?;
    let timescale = u64::from(read_u32(sidx, 8)?);
    if timescale == 0 {
        return None;
    }
    let (earliest, first_offset, mut at) = match version {
        0 => (
            u64::from(read_u32(sidx, 12)?),
            u64::from(read_u32(sidx, 16)?),
            20usize,
        ),
        _ => (read_u64(sidx, 12)?, read_u64(sidx, 20)?, 28usize),
    };
    let count = u16::from_be_bytes(sidx.get(at + 2..at + 4)?.try_into().ok()?);
    at += 4;

    let mut byte_offset = sidx_end.checked_add(usize::try_from(first_offset).ok()?)?;
    let mut pts = earliest;
    let mut segments = Vec::with_capacity(usize::from(count));

    for _ in 0..count {
        let word0 = read_u32(sidx, at)?;
        let ref_duration = read_u32(sidx, at + 4)?;
        let ref_type = word0 >> 31;
        let ref_size = (word0 & 0x7FFF_FFFF) as usize;
        at += 12;

        if ref_type == 0 {
            let start = Duration::from_secs_f64(pts as f64 / timescale as f64);
            segments.push(Segment {
                at: byte_offset,
                start,
            });
            pts = pts.saturating_add(u64::from(ref_duration));
        }
        byte_offset = byte_offset.checked_add(ref_size)?;
    }

    (!segments.is_empty()).then_some(Segments { head, segments })
}

fn child_box<'a>(data: &'a [u8], target: &[u8; 4]) -> Option<&'a [u8]> {
    let mut at = 0usize;
    while at + 8 <= data.len() {
        let (kind, body, end) = next_box(data, at)?;
        if &kind == target {
            return Some(body);
        }
        at = end;
    }
    None
}

fn timescale(full_box: &[u8]) -> Option<u64> {
    let version = *full_box.first()?;
    let offset = match version {
        1 => 20usize,
        _ => 12usize,
    };
    let scale = read_u32(full_box, offset)?;
    (scale > 0).then_some(u64::from(scale))
}

fn parse_elst(elst: &[u8]) -> Option<(u64, u64)> {
    let version = *elst.first()?;
    let count = read_u32(elst, 4)?;
    let (stride, mut at) = match version {
        1 => (20usize, 8usize),
        _ => (12usize, 8usize),
    };

    for _ in 0..count {
        let entry = elst.get(at..at + stride)?;
        let (segment_dur, media_time) = match version {
            1 => (
                u64::from_be_bytes(entry.get(0..8)?.try_into().ok()?),
                i64::from_be_bytes(entry.get(8..16)?.try_into().ok()?),
            ),
            _ => (
                u64::from(u32::from_be_bytes(entry.get(0..4)?.try_into().ok()?)),
                i64::from(i32::from_be_bytes(entry.get(4..8)?.try_into().ok()?)),
            ),
        };
        if media_time >= 0 {
            return Some((segment_dur, media_time as u64));
        }
        at += stride;
    }
    None
}

/// Wraps a `rodio::Source`, trimming front priming samples and optionally capping total duration.
pub struct TrimmedSource<S> {
    inner: S,
    channels: ChannelCount,
    sample_rate: SampleRate,
    skip_samples: u64,
    remaining_take_samples: Option<u64>,
    total_dur: Option<Duration>,
}

impl<S: Source> TrimmedSource<S> {
    /// Creates a trimmed source dropping `skip` from the front and yielding at most `take`.
    pub fn new(inner: S, skip: Duration, take: Option<Duration>) -> Self {
        let channels = inner.channels();
        let sample_rate = inner.sample_rate();
        let ch = u64::from(channels.get());
        let rate = u64::from(sample_rate.get());
        let skip_frames = ((skip.as_secs_f64() * rate as f64).round().max(0.0)) as u64;
        let skip_samples = skip_frames.saturating_mul(ch);
        let remaining_take_samples = take.map(|dur| {
            let take_frames = ((dur.as_secs_f64() * rate as f64).round().max(0.0)) as u64;
            take_frames.saturating_mul(ch)
        });
        let total_dur = take.or_else(|| inner.total_duration().map(|dur| dur.saturating_sub(skip)));

        Self {
            inner,
            channels,
            sample_rate,
            skip_samples,
            remaining_take_samples,
            total_dur,
        }
    }

    pub fn into_inner(self) -> S {
        self.inner
    }
}

impl<S: Source> Iterator for TrimmedSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        while self.skip_samples > 0 {
            self.inner.next()?;
            self.skip_samples -= 1;
        }
        if let Some(rem) = &mut self.remaining_take_samples {
            if *rem == 0 {
                return None;
            }
            let sample = self.inner.next()?;
            *rem -= 1;
            Some(sample)
        } else {
            self.inner.next()
        }
    }
}

impl<S: Source> Source for TrimmedSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        let span = self.inner.current_span_len()?;
        let capped = match self.remaining_take_samples {
            Some(rem) => span.min(usize::try_from(rem).unwrap_or(usize::MAX)),
            None => span,
        };
        let ch = usize::from(self.channels.get());
        // Preserve frame alignment when span length is clamped.
        let aligned = if ch > 1 {
            capped - (capped % ch)
        } else {
            capped
        };
        Some(if capped > 0 && aligned == 0 {
            capped
        } else {
            aligned
        })
    }

    fn channels(&self) -> ChannelCount {
        let _ = NonZero::new(1u16);
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total_dur
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    fn wrap_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let total = (8 + payload.len()) as u32;
        let mut out = Vec::with_capacity(8 + payload.len());
        out.extend_from_slice(&total.to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn parse_sidx_finds_segment_byte_offsets_for_instant_seek() {
        let ftyp = wrap_box(b"ftyp", b"isom\0\0\0\x01");
        let moov = wrap_box(b"moov", b"header_payload_here");
        let header_end = ftyp.len() + moov.len();

        // Build version 0 sidx with timescale = 1000, two 5000ms segments of 1024 and 2048 bytes.
        let mut sidx_body = Vec::new();
        sidx_body.extend_from_slice(&[0u8; 4]); // version=0, flags=0
        sidx_body.extend_from_slice(&1u32.to_be_bytes()); // reference_ID
        sidx_body.extend_from_slice(&1000u32.to_be_bytes()); // timescale = 1000 Hz
        sidx_body.extend_from_slice(&0u32.to_be_bytes()); // earliest_presentation_time = 0
        sidx_body.extend_from_slice(&0u32.to_be_bytes()); // first_offset = 0
        sidx_body.extend_from_slice(&0u16.to_be_bytes()); // reserved
        sidx_body.extend_from_slice(&2u16.to_be_bytes()); // reference_count = 2
                                                          // Entry 0: 1024 bytes, 5000 ticks (5.0s)
        sidx_body.extend_from_slice(&1024u32.to_be_bytes());
        sidx_body.extend_from_slice(&5000u32.to_be_bytes());
        sidx_body.extend_from_slice(&0u32.to_be_bytes());
        // Entry 1: 2048 bytes, 5000 ticks (5.0s)
        sidx_body.extend_from_slice(&2048u32.to_be_bytes());
        sidx_body.extend_from_slice(&5000u32.to_be_bytes());
        sidx_body.extend_from_slice(&0u32.to_be_bytes());

        let sidx = wrap_box(b"sidx", &sidx_body);
        let sidx_end = header_end + sidx.len();

        let mut file = Vec::new();
        file.extend_from_slice(&ftyp);
        file.extend_from_slice(&moov);
        file.extend_from_slice(&sidx);

        let segments = Segments::read(&file).expect("sidx should parse");
        assert_eq!(segments.count(), 2);

        let e0 = segments.entry(Duration::ZERO).expect("0s entry");
        assert_eq!(e0.head, header_end);
        assert_eq!(e0.graft, sidx_end);
        assert_eq!(e0.into, Duration::ZERO);

        let e1 = segments
            .entry(Duration::from_millis(6500))
            .expect("6.5s entry");
        assert_eq!(e1.head, header_end);
        assert_eq!(e1.graft, sidx_end + 1024);
        assert_eq!(e1.into, Duration::from_millis(1500));
    }

    #[test]
    fn parse_mp4_elst_extracts_priming_trim() {
        // mvhd version 0: 12 bytes before timescale (1000)
        let mut mvhd_body = vec![0u8; 24];
        mvhd_body[12..16].copy_from_slice(&1000u32.to_be_bytes());
        let mvhd = wrap_box(b"mvhd", &mvhd_body);

        // mdhd version 0: timescale = 48000
        let mut mdhd_body = vec![0u8; 20];
        mdhd_body[12..16].copy_from_slice(&48_000u32.to_be_bytes());
        let mdhd = wrap_box(b"mdhd", &mdhd_body);
        let mdia = wrap_box(b"mdia", &mdhd);

        // elst version 0: 1 entry, segment_duration = 3000ms, media_time = 2400 samples (50ms @ 48kHz)
        let mut elst_body = Vec::new();
        elst_body.extend_from_slice(&[0u8; 4]);
        elst_body.extend_from_slice(&1u32.to_be_bytes());
        elst_body.extend_from_slice(&3000u32.to_be_bytes());
        elst_body.extend_from_slice(&2400i32.to_be_bytes());
        elst_body.extend_from_slice(&[0, 1, 0, 0]);
        let elst = wrap_box(b"elst", &elst_body);
        let edts = wrap_box(b"edts", &elst);

        let mut trak_body = Vec::new();
        trak_body.extend_from_slice(&mdia);
        trak_body.extend_from_slice(&edts);
        let trak = wrap_box(b"trak", &trak_body);

        let mut moov_body = Vec::new();
        moov_body.extend_from_slice(&mvhd);
        moov_body.extend_from_slice(&trak);
        let moov = wrap_box(b"moov", &moov_body);

        let trim = Mp4Trim::from_mp4(&moov).expect("elst trim should parse");
        assert_eq!(trim.skip, Duration::from_millis(50));
        assert_eq!(trim.take, Some(Duration::from_millis(3000)));
    }

    #[test]
    fn trimmed_source_drops_priming_and_limits_duration() {
        // Stereo @ 10 Hz (20 samples/sec = 2 samples per 100ms). 60 samples = 3.0s.
        let samples: Vec<f32> = (0..60).map(|i| i as f32).collect();
        let src = SamplesBuffer::new(NonZero::new(2).unwrap(), NonZero::new(10).unwrap(), samples);
        // Skip 500ms (5 frames = 10 samples), take 1000ms (10 frames = 20 samples).
        let trimmed = TrimmedSource::new(
            src,
            Duration::from_millis(500),
            Some(Duration::from_millis(1000)),
        );
        let out: Vec<f32> = trimmed.collect();
        assert_eq!(out.len(), 20);
        assert_eq!(out[0], 10.0);
        assert_eq!(out[19], 29.0);
    }
}
