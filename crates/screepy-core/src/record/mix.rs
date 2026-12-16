//! One stereo track out of the system sound and the microphone, as on Linux
//! (`amix` with `normalize=0` and a limiter there). Buffers arrive per source with their
//! own time stamps; they are placed on a common 48 kHz timeline and summed.

pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
/// A buffer that starts this close to the end of the previous one continues it, so that
/// rounded time stamps leave neither holes nor doubled frames.
const JOIN: i64 = 480;
/// How long the mix waits for a source that has fallen behind, in frames.
pub const PATIENCE: i64 = 24_000;
/// A buffer further ahead than this has a broken time stamp.
const FAR: i64 = 10 * RATE as i64;
pub const LIMIT: f32 = 0.9;
const RELEASE: f32 = 0.9998;

const LPCM: u32 = u32::from_be_bytes(*b"lpcm");
const IS_FLOAT: u32 = 1;
const IS_BIG_ENDIAN: u32 = 1 << 1;
const IS_SIGNED: u32 = 1 << 2;
const IS_PLANAR: u32 = 1 << 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    System = 0,
    Mic = 1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    F32,
    I16,
    I32,
}

impl Sample {
    fn width(self) -> usize {
        match self {
            Sample::I16 => 2,
            Sample::F32 | Sample::I32 => 4,
        }
    }

    fn read(self, bytes: &[u8]) -> f32 {
        match (self, bytes) {
            (Sample::F32, [a, b, c, d, ..]) => f32::from_ne_bytes([*a, *b, *c, *d]),
            (Sample::I16, [a, b, ..]) => f32::from(i16::from_ne_bytes([*a, *b])) / 32_768.0,
            (Sample::I32, [a, b, c, d, ..]) => {
                (f64::from(i32::from_ne_bytes([*a, *b, *c, *d])) / 2_147_483_648.0) as f32
            }
            _ => 0.0,
        }
    }
}

/// How a source delivers its sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub rate: f64,
    pub channels: usize,
    pub sample: Sample,
    /// One plane per channel instead of interleaved frames.
    pub planar: bool,
}

impl Layout {
    /// From the fields of a Core Audio stream description; `None` for anything that is
    /// not native-endian linear PCM in 32-bit float or 16/32-bit integers.
    pub fn of(format: u32, flags: u32, rate: f64, channels: u32, bits: u32) -> Option<Layout> {
        if format != LPCM || flags & IS_BIG_ENDIAN != 0 {
            return None;
        }
        if !(8_000.0..=384_000.0).contains(&rate) || !(1..=8).contains(&channels) {
            return None;
        }
        let sample = match (flags & IS_FLOAT != 0, flags & IS_SIGNED != 0, bits) {
            (true, _, 32) => Sample::F32,
            (false, true, 16) => Sample::I16,
            (false, true, 32) => Sample::I32,
            _ => return None,
        };
        Some(Layout {
            rate,
            channels: channels as usize,
            sample,
            planar: flags & IS_PLANAR != 0,
        })
    }

    /// How many planes a buffer of this layout has.
    pub fn planes(&self) -> usize {
        if self.planar { self.channels } else { 1 }
    }

    fn frames(&self, planes: &[&[u8]]) -> usize {
        let width = self.sample.width();
        if self.planar {
            let used = self.channels.min(CHANNELS);
            if planes.len() < used {
                return 0;
            }
            planes[..used]
                .iter()
                .map(|p| p.len() / width)
                .min()
                .unwrap_or(0)
        } else {
            planes
                .first()
                .map_or(0, |p| p.len() / (width * self.channels))
        }
    }

    /// The buffer as interleaved stereo; a single channel goes to both sides, channels
    /// after the second are left out. Returns the number of frames.
    fn decode(&self, planes: &[&[u8]], out: &mut Vec<f32>) -> usize {
        out.clear();
        let frames = self.frames(planes);
        let width = self.sample.width();
        let second = usize::from(self.channels > 1);
        out.reserve(frames * CHANNELS);
        for i in 0..frames {
            let (left, right) = if self.planar {
                (&planes[0][i * width..], &planes[second][i * width..])
            } else {
                let at = i * self.channels * width;
                (&planes[0][at..], &planes[0][at + second * width..])
            };
            out.push(self.sample.read(left));
            out.push(self.sample.read(right));
        }
        frames
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Track {
    on: bool,
    /// The frame after the last one this source delivered.
    next: Option<i64>,
    /// Where the next output frame falls in the coming buffer, in input frames.
    phase: f64,
    last: [f32; CHANNELS],
}

#[derive(Debug)]
pub struct Mixer {
    tracks: [Track; 2],
    /// Time stamp of frame 0, in seconds.
    origin: Option<f64>,
    /// The frame `sum` starts at; everything before it was handed out.
    base: i64,
    sum: Vec<f32>,
    scratch: Vec<f32>,
    envelope: f32,
}

impl Mixer {
    pub fn new(system: bool, mic: bool) -> Mixer {
        let track = |on| Track {
            on,
            ..Track::default()
        };
        Mixer {
            tracks: [track(system), track(mic)],
            origin: None,
            base: 0,
            sum: Vec::new(),
            scratch: Vec::new(),
            envelope: 0.0,
        }
    }

    /// Stops waiting for a source that will not deliver.
    pub fn retire(&mut self, source: Source) {
        self.tracks[source as usize].on = false;
    }

    pub fn takes(&self, source: Source) -> bool {
        self.tracks[source as usize].on
    }

    /// Adds a buffer that starts at `at` seconds. A `silent` buffer only moves its source
    /// forward. False when the buffer was left out.
    pub fn push(
        &mut self,
        source: Source,
        at: f64,
        layout: &Layout,
        planes: &[&[u8]],
        silent: bool,
    ) -> bool {
        let Mixer {
            tracks,
            origin,
            base,
            sum,
            scratch,
            ..
        } = self;
        let track = &mut tracks[source as usize];
        if !track.on || !at.is_finite() {
            return false;
        }
        let frames = layout.decode(planes, scratch);
        if frames == 0 {
            return false;
        }
        let origin = *origin.get_or_insert(at);
        let wanted = ((at - origin) * f64::from(RATE)).round() as i64;
        if (wanted - *base).abs() > FAR {
            return false;
        }
        let start = match track.next {
            Some(next) if (wanted - next).abs() <= JOIN => next,
            _ => {
                track.phase = 0.0;
                track.last = [scratch[0], scratch[1]];
                wanted
            }
        };
        let step = layout.rate / f64::from(RATE);
        let last = (frames - 1) as f64;
        let mut at_input = track.phase;
        let mut made = 0i64;
        while at_input <= last {
            let frame = start + made;
            // Frames before `base` were handed out without this source.
            if frame >= *base && !silent {
                let whole = at_input.floor();
                let part = (at_input - whole) as f32;
                let a = if whole < 0.0 {
                    track.last
                } else {
                    let i = whole as usize * CHANNELS;
                    [scratch[i], scratch[i + 1]]
                };
                let j = (whole + 1.0) as usize;
                let b = if j < frames {
                    [scratch[j * CHANNELS], scratch[j * CHANNELS + 1]]
                } else {
                    a
                };
                let slot = (frame - *base) as usize * CHANNELS;
                if sum.len() < slot + CHANNELS {
                    sum.resize(slot + CHANNELS, 0.0);
                }
                sum[slot] += a[0] + (b[0] - a[0]) * part;
                sum[slot + 1] += a[1] + (b[1] - a[1]) * part;
            }
            made += 1;
            at_input += step;
        }
        track.phase = at_input - frames as f64;
        track.last = [
            scratch[(frames - 1) * CHANNELS],
            scratch[(frames - 1) * CHANNELS + 1],
        ];
        track.next = Some(start + made);
        true
    }

    /// The frame up to which every source has delivered, or up to which the mix stops
    /// waiting for the slowest one.
    fn complete(&self, all: bool) -> Option<i64> {
        let live = || self.tracks.iter().filter(|t| t.on);
        let lead = live().filter_map(|t| t.next).max()?;
        if all {
            return Some(lead);
        }
        let slowest = live().map(|t| t.next.unwrap_or(i64::MIN)).min()?;
        Some(slowest.max(lead - PATIENCE))
    }

    fn hand_out(&mut self, until: i64, out: &mut Vec<f32>) -> Option<i64> {
        let frames = usize::try_from(until - self.base).ok().filter(|n| *n > 0)?;
        let len = frames * CHANNELS;
        if self.sum.len() < len {
            self.sum.resize(len, 0.0);
        }
        if self.tracks.iter().all(|t| t.on) {
            for frame in self.sum[..len].as_chunks_mut::<CHANNELS>().0 {
                let peak = frame[0].abs().max(frame[1].abs());
                self.envelope = peak.max(self.envelope * RELEASE);
                if self.envelope > LIMIT {
                    let gain = LIMIT / self.envelope;
                    frame[0] *= gain;
                    frame[1] *= gain;
                }
            }
        }
        out.clear();
        out.extend_from_slice(&self.sum[..len]);
        self.sum.drain(..len);
        let first = self.base;
        self.base = until;
        let origin = (self.origin? * f64::from(RATE)).round() as i64;
        Some(origin + first)
    }

    /// Moves the finished frames into `out` as interleaved stereo. Returns the time of
    /// the first one, counted in frames at `RATE` on the clock of the time stamps.
    pub fn take(&mut self, out: &mut Vec<f32>) -> Option<i64> {
        let until = self.complete(false)?;
        self.hand_out(until, out)
    }

    /// The same for everything that is left, at the end of the recording.
    pub fn flush(&mut self, out: &mut Vec<f32>) -> Option<i64> {
        let until = self.complete(true)?;
        self.hand_out(until, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONO: Layout = Layout {
        rate: 48_000.0,
        channels: 1,
        sample: Sample::F32,
        planar: false,
    };
    const STEREO: Layout = Layout {
        rate: 48_000.0,
        channels: 2,
        sample: Sample::F32,
        planar: true,
    };

    fn bytes(samples: &[f32]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_ne_bytes()).collect()
    }

    fn flat(value: f32, frames: usize) -> Vec<u8> {
        bytes(&vec![value; frames])
    }

    fn system(m: &mut Mixer, at: f64, left: f32, right: f32, frames: usize) -> bool {
        let (l, r) = (flat(left, frames), flat(right, frames));
        m.push(Source::System, at, &STEREO, &[&l, &r], false)
    }

    fn mic(m: &mut Mixer, at: f64, value: f32, frames: usize, silent: bool) -> bool {
        let plane = flat(value, frames);
        m.push(Source::Mic, at, &MONO, &[&plane], silent)
    }

    #[test]
    fn stream_descriptions_are_read_or_refused() {
        let float_planar = Layout::of(LPCM, 1 | 8 | 32, 48_000.0, 2, 32).unwrap();
        assert_eq!(float_planar, STEREO);
        assert_eq!(float_planar.planes(), 2);
        let int = Layout::of(LPCM, 4 | 8, 44_100.0, 1, 16).unwrap();
        assert_eq!(
            (int.sample, int.planar, int.planes()),
            (Sample::I16, false, 1)
        );
        assert_eq!(
            Layout::of(LPCM, 4 | 8, 48_000.0, 2, 32).map(|l| l.sample),
            Some(Sample::I32)
        );
        assert_eq!(
            Layout::of(LPCM, 4 | 8 | 2, 48_000.0, 1, 16),
            None,
            "big endian"
        );
        assert_eq!(Layout::of(LPCM, 4 | 8, 48_000.0, 1, 24), None, "24 bit");
        assert_eq!(Layout::of(LPCM, 1, 48_000.0, 1, 64), None, "double");
        assert_eq!(Layout::of(LPCM, 1, 48_000.0, 0, 32), None);
        assert_eq!(Layout::of(LPCM, 1, 0.0, 1, 32), None);
        assert_eq!(
            Layout::of(u32::from_be_bytes(*b"aac "), 0, 48_000.0, 2, 0),
            None
        );
    }

    #[test]
    fn integers_and_interleaved_frames_are_decoded() {
        let layout = Layout {
            rate: 48_000.0,
            channels: 2,
            sample: Sample::I16,
            planar: false,
        };
        let data: Vec<u8> = [16_384i16, -16_384, 0, 32_767]
            .iter()
            .flat_map(|s| s.to_ne_bytes())
            .collect();
        let mut out = Vec::new();
        assert_eq!(layout.decode(&[&data], &mut out), 2);
        assert_eq!(out[..3], [0.5, -0.5, 0.0]);
        assert!((out[3] - 1.0).abs() < 1e-4);
        let wide = Layout {
            channels: 4,
            sample: Sample::F32,
            ..layout
        };
        let data = bytes(&[0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8]);
        assert_eq!(wide.decode(&[&data], &mut out), 2);
        assert_eq!(out, [0.1, 0.2, 0.5, 0.6], "only the first two channels");
        assert_eq!(STEREO.decode(&[&data], &mut out), 0, "a plane is missing");
    }

    #[test]
    fn the_microphone_alone_fills_both_sides() {
        let mut m = Mixer::new(false, true);
        let mut out = Vec::new();
        assert_eq!(m.take(&mut out), None);
        assert!(mic(&mut m, 100.0, 0.25, 480, false));
        assert_eq!(m.take(&mut out), Some(4_800_000));
        assert_eq!(out.len(), 960);
        assert!(out.iter().all(|s| *s == 0.25));
        assert!(mic(&mut m, 100.01, 0.5, 480, false));
        assert_eq!(m.take(&mut out), Some(4_800_480));
        assert!(out.iter().all(|s| *s == 0.5), "one source is not limited");
        assert!(!system(&mut m, 100.02, 0.1, 0.1, 480), "no such source");
    }

    #[test]
    fn both_sources_are_summed_where_they_overlap() {
        let mut m = Mixer::new(true, true);
        let mut out = Vec::new();
        assert!(system(&mut m, 10.0, 0.25, -0.25, 960));
        assert_eq!(m.take(&mut out), None, "the microphone has not arrived");
        // The microphone starts 5 ms later.
        assert!(mic(&mut m, 10.005, 0.125, 480, false));
        assert_eq!(m.take(&mut out), Some(480_000));
        assert_eq!(out.len(), 720 * 2, "up to the end of the slower source");
        assert_eq!(out[..2], [0.25, -0.25]);
        assert_eq!(out[239 * 2..240 * 2], [0.25, -0.25]);
        assert_eq!(out[240 * 2..241 * 2], [0.375, -0.125]);
        assert_eq!(out[719 * 2..], [0.375, -0.125]);
        assert!(mic(&mut m, 10.015, 0.125, 480, false));
        assert_eq!(m.take(&mut out), Some(480_720));
        assert_eq!(out.len(), 240 * 2, "the system sound ends at frame 960");
        assert_eq!(out[..2], [0.375, -0.125]);
    }

    #[test]
    fn a_muted_microphone_leaves_the_system_sound_alone() {
        let mut m = Mixer::new(true, true);
        let mut out = Vec::new();
        system(&mut m, 0.0, 0.5, 0.5, 960);
        assert!(mic(&mut m, 0.0, 0.25, 480, true));
        assert!(mic(&mut m, 0.01, 0.25, 480, false));
        assert_eq!(m.take(&mut out), Some(0));
        assert_eq!(out.len(), 960 * 2);
        assert!(out[..480 * 2].iter().all(|s| *s == 0.5));
        assert!(out[480 * 2..].iter().all(|s| *s == 0.75));

        let mut alone = Mixer::new(false, true);
        assert!(mic(&mut alone, 0.0, 0.25, 480, true));
        assert_eq!(alone.take(&mut out), Some(0));
        assert_eq!(out, vec![0.0; 960], "silence keeps the track going");
    }

    #[test]
    fn rounded_time_stamps_leave_no_holes_but_real_gaps_stay() {
        let mut m = Mixer::new(false, true);
        let mut out = Vec::new();
        mic(&mut m, 0.0, 0.5, 480, false);
        // 0.3 ms late: still the continuation.
        mic(&mut m, 0.0103, 0.5, 480, false);
        assert_eq!(m.take(&mut out), Some(0));
        assert_eq!(out.len(), 960 * 2);
        assert!(out.iter().all(|s| *s == 0.5));
        // Half a second is missing.
        mic(&mut m, 0.52, 0.5, 480, false);
        assert_eq!(m.take(&mut out), Some(960));
        assert_eq!(out.len(), (24_960 + 480 - 960) * 2);
        assert!(out[..24_000 * 2].iter().all(|s| *s == 0.0));
        assert!(out[24_000 * 2..].iter().all(|s| *s == 0.5));
    }

    #[test]
    fn the_mix_does_not_wait_forever_for_a_source() {
        let mut m = Mixer::new(true, true);
        let mut out = Vec::new();
        for i in 0..25 {
            system(&mut m, f64::from(i) * 0.02, 0.5, 0.5, 960);
        }
        assert_eq!(m.take(&mut out), None, "half a second of patience");
        system(&mut m, 0.5, 0.5, 0.5, 960);
        assert_eq!(m.take(&mut out), Some(0));
        assert_eq!(out.len(), 960 * 2);
        // What the microphone delivers for the part that is gone is dropped, the rest
        // is mixed in.
        assert!(mic(&mut m, 0.0, 0.25, 1920, false));
        assert_eq!(m.take(&mut out), Some(960));
        assert_eq!(out.len(), 960 * 2);
        assert!(out.iter().all(|s| *s == 0.75));

        let mut gone = Mixer::new(true, true);
        system(&mut gone, 0.0, 0.5, 0.5, 960);
        assert!(gone.takes(Source::Mic));
        gone.retire(Source::Mic);
        assert!(!gone.takes(Source::Mic));
        assert_eq!(gone.take(&mut out), Some(0));
        assert_eq!(out.len(), 960 * 2);
        assert!(!mic(&mut gone, 0.0, 0.25, 480, false));
    }

    #[test]
    fn other_sample_rates_are_brought_to_48_khz() {
        let slow = Layout {
            rate: 24_000.0,
            ..MONO
        };
        let ramp = |from: usize| -> Vec<u8> {
            bytes(
                &(from..from + 240)
                    .map(|i| i as f32 / 1000.0)
                    .collect::<Vec<_>>(),
            )
        };
        let mut m = Mixer::new(false, true);
        let mut out = Vec::new();
        let mut all = Vec::new();
        for i in 0..4 {
            assert!(m.push(
                Source::Mic,
                f64::from(i) * 0.01,
                &slow,
                &[&ramp(i as usize * 240)],
                false
            ));
            m.take(&mut out);
            all.extend(out.iter().step_by(2).copied());
        }
        // 960 input frames become twice as many, give or take the last half step.
        assert!((1919..=1920).contains(&all.len()), "{}", all.len());
        for (i, s) in all.iter().enumerate() {
            assert!((s - i as f32 / 2000.0).abs() < 1e-4, "frame {i}: {s}");
        }

        let cd = Layout {
            rate: 44_100.0,
            ..MONO
        };
        let mut m = Mixer::new(false, true);
        let mut frames = 0;
        for i in 0..100 {
            m.push(
                Source::Mic,
                f64::from(i) * 0.01,
                &cd,
                &[&flat(0.5, 441)],
                false,
            );
            m.take(&mut out);
            assert!(out.iter().all(|s| (*s - 0.5).abs() < 1e-6));
            frames += out.len() / 2;
        }
        assert!((47_999..=48_000).contains(&frames), "{frames}");
    }

    #[test]
    fn a_loud_sum_is_held_under_the_limit() {
        let mut m = Mixer::new(true, true);
        let mut out = Vec::new();
        system(&mut m, 0.0, 0.8, -0.8, 960);
        mic(&mut m, 0.0, 0.8, 960, false);
        m.take(&mut out);
        let peak = out.iter().fold(0f32, |p, s| p.max(s.abs()));
        assert!(peak <= LIMIT + 1e-6, "{peak}");
        assert!(
            (out[0] - LIMIT).abs() < 1e-6,
            "the louder side sits at the limit"
        );
        assert_eq!(out[1], 0.0, "opposite signs cancel");
        // Quiet sums pass unchanged once the limiter has let go.
        for i in 1..60 {
            system(&mut m, f64::from(i) * 0.02, 0.1, 0.1, 960);
            mic(&mut m, f64::from(i) * 0.02, 0.1, 960, false);
            m.take(&mut out);
        }
        assert!((out[out.len() - 1] - 0.2).abs() < 1e-6);
    }

    #[test]
    fn the_end_hands_out_what_is_left() {
        let mut m = Mixer::new(true, true);
        let mut out = Vec::new();
        assert_eq!(m.flush(&mut out), None);
        system(&mut m, 2.0, 0.5, 0.5, 960);
        mic(&mut m, 2.0, 0.25, 480, false);
        assert_eq!(m.take(&mut out), Some(96_000));
        assert_eq!(out.len(), 480 * 2);
        assert_eq!(m.flush(&mut out), Some(96_480));
        assert_eq!(out.len(), 480 * 2);
        assert!(out.iter().all(|s| *s == 0.5));
        assert_eq!(m.flush(&mut out), None);
        assert!(!system(&mut m, 500.0, 0.5, 0.5, 960), "a broken time stamp");
        assert!(!system(&mut m, f64::NAN, 0.5, 0.5, 960));
    }
}
