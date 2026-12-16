use std::ffi::c_void;
use std::mem::{offset_of, size_of, size_of_val};
use std::path::Path;
use std::ptr::{self, NonNull};
use std::sync::mpsc;

use anyhow::{Context, Result, anyhow, bail};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_av_foundation::{
    AVAssetWriter, AVAssetWriterInput, AVAssetWriterStatus, AVFileTypeMPEG4, AVMediaTypeAudio,
    AVMediaTypeVideo, AVVideoAllowFrameReorderingKey, AVVideoAverageBitRateKey, AVVideoCodecKey,
    AVVideoCodecTypeH264, AVVideoCompressionPropertiesKey, AVVideoExpectedSourceFrameRateKey,
    AVVideoHeightKey, AVVideoMaxKeyFrameIntervalKey, AVVideoProfileLevelH264HighAutoLevel,
    AVVideoProfileLevelKey, AVVideoWidthKey,
};
use objc2_avf_audio::{AVEncoderBitRateKey, AVFormatIDKey, AVNumberOfChannelsKey, AVSampleRateKey};
use objc2_core_audio_types::{
    AudioBuffer, AudioBufferList, AudioStreamBasicDescription, kAudioFormatFlagIsFloat,
    kAudioFormatFlagIsPacked, kAudioFormatLinearPCM,
};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{
    CMAudioFormatDescription, CMAudioFormatDescriptionCreate,
    CMAudioFormatDescriptionGetStreamBasicDescription,
    CMAudioSampleBufferCreateReadyWithPacketDescriptions, CMBlockBuffer, CMFormatDescription,
    CMItemCount, CMSampleBuffer, CMTime, kCMBlockBufferAssureMemoryNowFlag,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSURL};
use screepy_core::record;
use screepy_core::record::mix::{self, Layout, Mixer, Source};

use super::reply::wait;

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u32 = 2;
const AAC: u32 = u32::from_be_bytes(*b"aac ");
const AAC_BIT_RATE: u32 = 128_000;
/// More planes than this are not read; `Layout::of` takes at most eight channels.
const MAX_PLANES: usize = 8;
const KEY_FRAME_SECONDS: u32 = 2;
/// `kVTCompressionPropertyKey_DataRateLimits`: bytes and seconds, a hard limit.
const DATA_RATE_LIMITS: &str = "DataRateLimits";
const LONGEST_TAIL: f64 = 600.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Written {
    pub frames: u64,
    pub dropped: u64,
    pub audio: u64,
    pub mic: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoding {
    pub size: (u32, u32),
    pub fps: u32,
    pub bit_rate: u32,
    pub system: bool,
    pub mic: bool,
}

pub struct Writer {
    writer: Retained<AVAssetWriter>,
    video: Retained<AVAssetWriterInput>,
    /// The one sound track: the system sound as it arrives, or the mix.
    audio: Option<Retained<AVAssetWriterInput>>,
    mix: Option<Mix>,
    last: f64,
    started: bool,
    failed: Option<String>,
    written: Written,
}

fn settings(pairs: &[(&NSString, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys: Vec<&NSString> = pairs.iter().map(|p| p.0).collect();
    let values: Vec<&AnyObject> = pairs.iter().map(|p| p.1).collect();
    NSDictionary::from_slices(&keys, &values)
}

fn constant<T: ?Sized>(value: Option<&'static T>, name: &str) -> Result<&'static T> {
    value.with_context(|| format!("{name} is not available on this system"))
}

fn audio_input(
    writer: &AVAssetWriter,
    channels: u32,
    bit_rate: u32,
) -> Result<Retained<AVAssetWriterInput>> {
    let (format, rate, channels, bits) = (
        NSNumber::new_u32(AAC),
        NSNumber::new_u32(SAMPLE_RATE),
        NSNumber::new_u32(channels),
        NSNumber::new_u32(bit_rate),
    );
    let audio_settings = settings(&[
        (
            constant(unsafe { AVFormatIDKey }, "AVFormatIDKey")?,
            format.as_ref(),
        ),
        (
            constant(unsafe { AVSampleRateKey }, "AVSampleRateKey")?,
            rate.as_ref(),
        ),
        (
            constant(unsafe { AVNumberOfChannelsKey }, "AVNumberOfChannelsKey")?,
            channels.as_ref(),
        ),
        (
            constant(unsafe { AVEncoderBitRateKey }, "AVEncoderBitRateKey")?,
            bits.as_ref(),
        ),
    ]);
    let input = unsafe {
        AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
            constant(AVMediaTypeAudio, "AVMediaTypeAudio")?,
            Some(&audio_settings),
        )
    };
    unsafe { input.setExpectsMediaDataInRealTime(true) };
    if !unsafe { writer.canAddInput(&input) } {
        bail!("the writer refuses an AAC input");
    }
    unsafe { writer.addInput(&input) };
    Ok(input)
}

/// With the microphone on, the sources are mixed here into one stereo track.
struct Mix {
    mixer: Mixer,
    format: CFRetained<CMFormatDescription>,
    out: Vec<f32>,
    /// A warning for a chunk that could not be wrapped was logged.
    warned: bool,
}

/// The layout of `AudioBufferList` with room for `MAX_PLANES` buffers.
#[repr(C)]
struct Planes {
    count: u32,
    buffers: [AudioBuffer; MAX_PLANES],
}

fn layout_of(sample: &CMSampleBuffer) -> Option<Layout> {
    let format = unsafe { sample.format_description() }?;
    let basic = unsafe { CMAudioFormatDescriptionGetStreamBasicDescription(&format) };
    let basic = unsafe { basic.as_ref() }?;
    Layout::of(
        basic.mFormatID,
        basic.mFormatFlags,
        basic.mSampleRate,
        basic.mChannelsPerFrame,
        basic.mBitsPerChannel,
    )
}

/// Runs `act` on the bytes of a sound buffer, one slice per plane. `None` when the
/// buffer does not hand them out.
fn with_planes<R>(
    sample: &CMSampleBuffer,
    layout: &Layout,
    act: impl FnOnce(&[&[u8]]) -> R,
) -> Option<R> {
    let wanted = layout.planes();
    if wanted == 0 || wanted > MAX_PLANES {
        return None;
    }
    let empty = AudioBuffer {
        mNumberChannels: 0,
        mDataByteSize: 0,
        mData: ptr::null_mut(),
    };
    let mut list = Planes {
        count: 0,
        buffers: [empty; MAX_PLANES],
    };
    let size = offset_of!(Planes, buffers) + wanted * size_of::<AudioBuffer>();
    let mut block: *mut CMBlockBuffer = ptr::null_mut();
    let status = unsafe {
        sample.audio_buffer_list_with_retained_block_buffer(
            ptr::null_mut(),
            (&raw mut list).cast::<AudioBufferList>(),
            size,
            None,
            None,
            0,
            &mut block,
        )
    };
    // The list points into this block; it is released when the slices are gone.
    let _held = NonNull::new(block).map(|b| unsafe { CFRetained::from_raw(b) });
    if status != 0 || list.count as usize != wanted {
        return None;
    }
    let mut planes: [&[u8]; MAX_PLANES] = [&[]; MAX_PLANES];
    for (plane, buffer) in planes.iter_mut().zip(&list.buffers[..wanted]) {
        if buffer.mData.is_null() {
            return None;
        }
        // The buffer holds `mDataByteSize` bytes, kept alive by `_held`.
        *plane = unsafe {
            std::slice::from_raw_parts(buffer.mData.cast::<u8>(), buffer.mDataByteSize as usize)
        };
    }
    Some(act(&planes[..wanted]))
}

/// What the mix is handed to the encoder as: 48 kHz, interleaved stereo, 32-bit float.
fn mix_format() -> Result<CFRetained<CMFormatDescription>> {
    let frame = (mix::CHANNELS * size_of::<f32>()) as u32;
    let mut basic = AudioStreamBasicDescription {
        mSampleRate: f64::from(mix::RATE),
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
        mBytesPerPacket: frame,
        mFramesPerPacket: 1,
        mBytesPerFrame: frame,
        mChannelsPerFrame: mix::CHANNELS as u32,
        mBitsPerChannel: 32,
        mReserved: 0,
    };
    let mut out: *const CMAudioFormatDescription = ptr::null();
    let status = unsafe {
        CMAudioFormatDescriptionCreate(
            None,
            NonNull::from(&mut basic),
            0,
            ptr::null(),
            0,
            ptr::null(),
            None,
            NonNull::from(&mut out),
        )
    };
    let format = NonNull::new(out.cast_mut()).map(|f| unsafe { CFRetained::from_raw(f) });
    match format {
        Some(format) if status == 0 => Ok(format),
        _ => bail!("cannot describe the mixed sound ({status})"),
    }
}

/// Wraps interleaved stereo frames for the encoder. `first` is the time of the first
/// frame, counted in frames.
fn pcm_buffer(
    format: &CMFormatDescription,
    samples: &[f32],
    first: i64,
) -> Option<CFRetained<CMSampleBuffer>> {
    let bytes = size_of_val(samples);
    let source = NonNull::new(samples.as_ptr().cast_mut().cast::<c_void>())?;
    let mut block: *mut CMBlockBuffer = ptr::null_mut();
    let status = unsafe {
        CMBlockBuffer::create_with_memory_block(
            None,
            ptr::null_mut(),
            bytes,
            None,
            ptr::null(),
            0,
            bytes,
            kCMBlockBufferAssureMemoryNowFlag,
            NonNull::from(&mut block),
        )
    };
    let block = NonNull::new(block).map(|b| unsafe { CFRetained::from_raw(b) })?;
    if status != 0 {
        return None;
    }
    // `source` points at `bytes` bytes and the block was created with that length.
    if unsafe { CMBlockBuffer::replace_data_bytes(source, &block, 0, bytes) } != 0 {
        return None;
    }
    let at = unsafe { CMTime::new(first, mix::RATE as i32) };
    let mut out: *mut CMSampleBuffer = ptr::null_mut();
    let status = unsafe {
        CMAudioSampleBufferCreateReadyWithPacketDescriptions(
            None,
            &block,
            format,
            (samples.len() / mix::CHANNELS) as CMItemCount,
            at,
            ptr::null(),
            NonNull::from(&mut out),
        )
    };
    let buffer = NonNull::new(out).map(|b| unsafe { CFRetained::from_raw(b) })?;
    (status == 0).then_some(buffer)
}

/// The H.264 settings; `capped` adds the hard bit rate limit next to the average.
fn video_settings(
    encoding: &Encoding,
    capped: bool,
) -> Result<Retained<NSDictionary<NSString, AnyObject>>> {
    let (width, height) = encoding.size;
    let codec = constant(unsafe { AVVideoCodecTypeH264 }, "AVVideoCodecTypeH264")?;
    let (w, h) = (NSNumber::new_u32(width), NSNumber::new_u32(height));
    let fps = encoding.fps.max(1);
    let (bits, rate, key_frames, reorder) = (
        NSNumber::new_u32(encoding.bit_rate),
        NSNumber::new_u32(fps),
        NSNumber::new_u32(fps * KEY_FRAME_SECONDS),
        NSNumber::new_bool(false),
    );
    let profile = constant(
        unsafe { AVVideoProfileLevelH264HighAutoLevel },
        "AVVideoProfileLevelH264HighAutoLevel",
    )?;
    // VideoToolbox treats the average as a wish and passes it freely on busy pictures;
    // the limit is what it may not pass in any window of that many seconds.
    let (cap_bytes, cap_seconds) = record::rate_cap(encoding.bit_rate);
    let limits = NSArray::from_retained_slice(&[
        NSNumber::new_u32(cap_bytes),
        NSNumber::new_u32(cap_seconds),
    ]);
    let limit_key = NSString::from_str(DATA_RATE_LIMITS);
    let mut pairs: Vec<(&NSString, &AnyObject)> = vec![
        (
            constant(
                unsafe { AVVideoAverageBitRateKey },
                "AVVideoAverageBitRateKey",
            )?,
            bits.as_ref(),
        ),
        (
            constant(
                unsafe { AVVideoExpectedSourceFrameRateKey },
                "AVVideoExpectedSourceFrameRateKey",
            )?,
            rate.as_ref(),
        ),
        (
            constant(
                unsafe { AVVideoMaxKeyFrameIntervalKey },
                "AVVideoMaxKeyFrameIntervalKey",
            )?,
            key_frames.as_ref(),
        ),
        (
            constant(
                unsafe { AVVideoAllowFrameReorderingKey },
                "AVVideoAllowFrameReorderingKey",
            )?,
            reorder.as_ref(),
        ),
        (
            constant(unsafe { AVVideoProfileLevelKey }, "AVVideoProfileLevelKey")?,
            profile.as_ref(),
        ),
    ];
    if capped {
        pairs.push((&limit_key, limits.as_ref()));
    }
    let compression = settings(&pairs);
    let video_settings = settings(&[
        (
            constant(unsafe { AVVideoCodecKey }, "AVVideoCodecKey")?,
            codec.as_ref(),
        ),
        (
            constant(unsafe { AVVideoWidthKey }, "AVVideoWidthKey")?,
            w.as_ref(),
        ),
        (
            constant(unsafe { AVVideoHeightKey }, "AVVideoHeightKey")?,
            h.as_ref(),
        ),
        (
            constant(
                unsafe { AVVideoCompressionPropertiesKey },
                "AVVideoCompressionPropertiesKey",
            )?,
            compression.as_ref(),
        ),
    ]);
    Ok(video_settings)
}

impl Writer {
    pub fn create(path: &Path, encoding: &Encoding) -> Result<Writer> {
        let (width, height) = encoding.size;
        let _ = std::fs::remove_file(path);
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        let file_type = constant(unsafe { AVFileTypeMPEG4 }, "AVFileTypeMPEG4")?;
        let writer = unsafe { AVAssetWriter::assetWriterWithURL_fileType_error(&url, file_type) }
            .map_err(|e| {
            anyhow!(
                "cannot create {}: {}",
                path.display(),
                e.localizedDescription()
            )
        })?;

        let media = constant(unsafe { AVMediaTypeVideo }, "AVMediaTypeVideo")?;
        let capped = video_settings(encoding, true)?;
        let video_settings =
            if unsafe { writer.canApplyOutputSettings_forMediaType(Some(&capped), media) } {
                capped
            } else {
                screepy_core::log_warn!(
                    "the encoder takes no bit rate limit, video.quality sets the average only"
                );
                video_settings(encoding, false)?
            };
        let video = unsafe {
            AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                media,
                Some(&video_settings),
            )
        };
        unsafe { video.setExpectsMediaDataInRealTime(true) };
        if !unsafe { writer.canAddInput(&video) } {
            bail!("the writer refuses a {width}x{height} H.264 input");
        }
        unsafe { writer.addInput(&video) };

        // One stereo track whatever the sources are, as on Linux.
        let audio = if encoding.system || encoding.mic {
            Some(audio_input(&writer, CHANNELS, AAC_BIT_RATE)?)
        } else {
            None
        };
        let mix = if encoding.mic {
            Some(Mix {
                mixer: Mixer::new(encoding.system, true),
                format: mix_format()?,
                out: Vec::new(),
                warned: false,
            })
        } else {
            None
        };

        if !unsafe { writer.startWriting() } {
            bail!("cannot start writing: {}", reason(&writer));
        }
        Ok(Writer {
            writer,
            video,
            audio,
            mix,
            last: 0.0,
            started: false,
            failed: None,
            written: Written::default(),
        })
    }

    pub fn video(&mut self, sample: &CMSampleBuffer) {
        if self.failed.is_some() {
            return;
        }
        let at = unsafe { sample.presentation_time_stamp() };
        if !self.started {
            unsafe { self.writer.startSessionAtSourceTime(at) };
            self.started = true;
        }
        if !unsafe { self.video.isReadyForMoreMediaData() } {
            self.written.dropped += 1;
        } else if unsafe { self.video.appendSampleBuffer(sample) } {
            self.written.frames += 1;
            self.last = unsafe { at.seconds() };
        } else {
            self.failed = Some(reason(&self.writer));
        }
    }

    fn sound(&mut self, input: &AVAssetWriterInput, sample: &CMSampleBuffer) -> bool {
        if !self.started || self.failed.is_some() || !unsafe { input.isReadyForMoreMediaData() } {
            return false;
        }
        if unsafe { input.appendSampleBuffer(sample) } {
            return true;
        }
        self.failed = Some(reason(&self.writer));
        false
    }

    /// A buffer of the system sound.
    pub fn audio(&mut self, sample: &CMSampleBuffer) {
        if self.mix.is_some() {
            if self.feed(Source::System, sample, false) {
                self.written.audio += 1;
            }
        } else if let Some(input) = self.audio.clone()
            && self.sound(&input, sample)
        {
            self.written.audio += 1;
        }
    }

    /// A buffer of the microphone; `silent` while it is switched off, which keeps the
    /// track running without its sound.
    pub fn mic(&mut self, sample: &CMSampleBuffer, silent: bool) {
        if self.feed(Source::Mic, sample, silent) {
            self.written.mic += 1;
        }
    }

    /// Puts a buffer into the mix and writes what the mix has finished. A source whose
    /// format cannot be read is left out instead of risking the whole file.
    fn feed(&mut self, source: Source, sample: &CMSampleBuffer, silent: bool) -> bool {
        if !self.started || self.failed.is_some() {
            return false;
        }
        let Some(mix) = self.mix.as_mut() else {
            return false;
        };
        if !mix.mixer.takes(source) {
            return false;
        }
        let at = unsafe { sample.presentation_time_stamp().seconds() };
        let taken = layout_of(sample).and_then(|layout| {
            with_planes(sample, &layout, |planes| {
                mix.mixer.push(source, at, &layout, planes, silent)
            })
        });
        if taken.is_none() {
            mix.mixer.retire(source);
            match source {
                Source::Mic => screepy_core::log_warn!(
                    "the microphone delivers a format that cannot be recorded"
                ),
                Source::System => screepy_core::log_warn!(
                    "the system sound arrives in a format that cannot be recorded"
                ),
            }
        }
        self.drain(false);
        taken.unwrap_or(false)
    }

    /// Hands the finished part of the mix to the encoder; all of it at the end.
    fn drain(&mut self, all: bool) {
        let (Some(input), Some(mix)) = (self.audio.clone(), self.mix.as_mut()) else {
            return;
        };
        let first = if all {
            mix.mixer.flush(&mut mix.out)
        } else {
            mix.mixer.take(&mut mix.out)
        };
        let Some(first) = first else {
            return;
        };
        if self.failed.is_some() || !unsafe { input.isReadyForMoreMediaData() } {
            return;
        }
        let Some(buffer) = pcm_buffer(&mix.format, &mix.out, first) else {
            if !mix.warned {
                mix.warned = true;
                screepy_core::log_warn!("a piece of the mixed sound could not be written");
            }
            return;
        };
        if !unsafe { input.appendSampleBuffer(&buffer) } {
            self.failed = Some(reason(&self.writer));
        }
    }

    /// Ends the file. `end` is the time of the last frame the stream reported, changed
    /// or not: the picture stays until then.
    pub fn finish(mut self, end: Option<CMTime>) -> Result<Written> {
        if self.started {
            self.drain(true);
        }
        if let Some(why) = self.failed {
            bail!("writing failed: {why}");
        }
        if !self.started {
            bail!("no frame arrived, nothing was written");
        }
        unsafe { self.video.markAsFinished() };
        if let Some(input) = self.audio.as_ref() {
            unsafe { input.markAsFinished() };
        }
        if let Some(end) = end {
            let tail = unsafe { end.seconds() } - self.last;
            if tail > 0.0 && tail < LONGEST_TAIL {
                unsafe { self.writer.endSessionAtSourceTime(end) };
            }
        }
        let (tx, rx) = mpsc::channel();
        let done = RcBlock::new(move || {
            let _ = tx.send(());
        });
        unsafe { self.writer.finishWritingWithCompletionHandler(&done) };
        wait(&rx, "finish writing")?;
        if unsafe { self.writer.status() } != AVAssetWriterStatus::Completed {
            bail!("cannot finish the file: {}", reason(&self.writer));
        }
        Ok(self.written)
    }
}

fn reason(writer: &AVAssetWriter) -> String {
    unsafe { writer.error() }.map_or_else(
        || "unknown error".to_owned(),
        |e| e.localizedDescription().to_string(),
    )
}
