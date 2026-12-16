use std::fs::File;
use std::io::BufWriter;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, PoisonError};

use anyhow::{Context, Result, anyhow, bail};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use image::RgbaImage;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGImage, kCGColorSpaceSRGB};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSString,
};
use objc2_screen_capture_kit::{
    SCContentFilter, SCFrameStatus, SCScreenshotManager, SCStream, SCStreamConfiguration,
    SCStreamDelegate, SCStreamFrameInfoStatus, SCStreamOutput, SCStreamOutputType,
};
use screepy_core::geom::Rect;
use screepy_core::record::gif::GifWriter;

use super::capture;
use super::host::{RecordSpec, Recorded, Target};
use super::reply::{Carry, describe, wait};
use super::writer::{CHANNELS, Encoding, SAMPLE_RATE, Writer};

const BGRA: u32 = u32::from_be_bytes(*b"BGRA");
const QUEUE_DEPTH: isize = 6;

// ---- GIF sink

struct GifSink {
    writer: Option<GifWriter<BufWriter<File>>>,
    failed: Option<String>,
}

impl GifSink {
    fn frame(&mut self, sample: &CMSampleBuffer, at_ms: u64) {
        let Some(writer) = self.writer.as_mut() else {
            return;
        };
        if self.failed.is_some() {
            return;
        }
        let Some(pixels) = (unsafe { sample.image_buffer() }) else {
            return;
        };
        if unsafe { CVPixelBufferLockBaseAddress(&pixels, CVPixelBufferLockFlags::ReadOnly) } != 0 {
            return;
        }
        let base = CVPixelBufferGetBaseAddress(&pixels);
        let stride = CVPixelBufferGetBytesPerRow(&pixels);
        let rows = CVPixelBufferGetHeight(&pixels);
        if !base.is_null() && stride > 0 && rows > 0 {
            // The buffer is locked and holds `rows` rows of `stride` bytes.
            let bytes = unsafe { std::slice::from_raw_parts(base.cast::<u8>(), stride * rows) };
            if let Err(e) = writer.push_bgra(bytes, stride, at_ms) {
                self.failed = Some(format!("{e:#}"));
            }
        }
        unsafe { CVPixelBufferUnlockBaseAddress(&pixels, CVPixelBufferLockFlags::ReadOnly) };
    }

    fn finish(mut self, end_ms: u64) -> Result<u64> {
        if let Some(why) = self.failed.take() {
            bail!("writing failed: {why}");
        }
        let writer = self.writer.take().context("the GIF has no writer")?;
        let (out, stats) = writer.finish(end_ms)?;
        out.into_inner()
            .map_err(|e| anyhow!("cannot finish the GIF: {}", e.error()))?
            .sync_all()
            .context("cannot finish the GIF")?;
        Ok(stats.frames)
    }
}

// ---- sample sink

enum Sink {
    Mp4(Writer),
    Gif(GifSink),
}

#[derive(Default)]
struct State {
    sink: Option<Sink>,
    first: Option<f64>,
    last: Option<Carry<CMTime>>,
    gif_frames: u64,
}

struct Ivars {
    state: Mutex<State>,
    muted: AtomicBool,
    on_end: fn(),
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "ScreepyStreamOutput"]
    #[ivars = Ivars]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn output(&self, _stream: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            // The queue stays busy for the whole recording; without a pool of its own
            // what a buffer leaves behind would wait for the queue to go idle.
            autoreleasepool(|_| self.take(sample, kind));
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _stream: &SCStream, error: &NSError) {
            screepy_core::log_warn!(
                "the system ended the stream: {} ({} {})",
                error.localizedDescription(),
                error.domain(),
                error.code()
            );
            (self.ivars().on_end)();
        }
    }
);

impl Output {
    fn new(sink: Sink, on_end: fn()) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars {
            state: Mutex::new(State {
                sink: Some(sink),
                ..State::default()
            }),
            muted: AtomicBool::new(false),
            on_end,
        });
        unsafe { msg_send![super(this), init] }
    }

    fn take(&self, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
        if !unsafe { sample.is_valid() } {
            return;
        }
        let mut state = self
            .ivars()
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let state = &mut *state;
        if kind == SCStreamOutputType::Screen {
            let at = unsafe { sample.presentation_time_stamp() };
            let seconds = unsafe { at.seconds() };
            if !seconds.is_finite() {
                return;
            }
            let whole = complete(sample);
            if state.first.is_none() && !whole {
                return;
            }
            let first = *state.first.get_or_insert(seconds);
            state.last = Some(Carry(at));
            if !whole {
                return;
            }
            match state.sink.as_mut() {
                Some(Sink::Mp4(writer)) => writer.video(sample),
                Some(Sink::Gif(gif)) => {
                    let at_ms = ((seconds - first).max(0.0) * 1000.0).round() as u64;
                    gif.frame(sample, at_ms);
                    state.gif_frames += 1;
                }
                None => {}
            }
        } else if let Some(Sink::Mp4(writer)) = state.sink.as_mut() {
            if kind == SCStreamOutputType::Audio {
                writer.audio(sample);
            } else if kind == SCStreamOutputType::Microphone {
                writer.mic(sample, self.ivars().muted.load(Ordering::Relaxed));
            }
        }
    }
}

fn status(sample: &CMSampleBuffer) -> Option<isize> {
    let attachments = unsafe { sample.sample_attachments_array(false) }?;
    let list: &NSArray<NSDictionary<NSString, AnyObject>> =
        unsafe { &*(&raw const *attachments).cast() };
    let first = list.firstObject()?;
    let value = first.objectForKey(unsafe { SCStreamFrameInfoStatus })?;
    let number = value.downcast::<NSNumber>().ok()?;
    Some(number.integerValue())
}

fn complete(sample: &CMSampleBuffer) -> bool {
    if unsafe { sample.image_buffer() }.is_none() {
        return false;
    }
    status(sample).is_none_or(|s| s == SCFrameStatus::Complete.0)
}

// ---- stream

pub struct Stream {
    stream: Retained<SCStream>,
    output: Retained<Output>,
}

fn configuration(source: &Rect, size: (u32, u32)) -> Retained<SCStreamConfiguration> {
    let config = unsafe { SCStreamConfiguration::new() };
    let source = CGRect::new(
        CGPoint::new(source.x, source.y),
        CGSize::new(source.w, source.h),
    );
    unsafe {
        config.setSourceRect(source);
        config.setWidth(size.0 as usize);
        config.setHeight(size.1 as usize);
        config.setScalesToFit(true);
        config.setColorSpaceName(kCGColorSpaceSRGB);
    }
    config
}

impl Stream {
    pub fn start(spec: &RecordSpec, on_end: fn()) -> Result<Stream> {
        let filter = capture::filter_without(spec.display, &spec.hide)?;
        let config = configuration(&spec.source, spec.size);
        let sound = matches!(spec.target, Target::Mp4 { .. });
        let (system, mic) = (sound && spec.system, sound && spec.mic);
        unsafe {
            config.setMinimumFrameInterval(CMTime::new(1, spec.fps.max(1) as i32));
            config.setPixelFormat(BGRA);
            config.setShowsCursor(true);
            config.setQueueDepth(QUEUE_DEPTH);
            config.setCapturesAudio(system);
            config.setExcludesCurrentProcessAudio(true);
            config.setSampleRate(SAMPLE_RATE as isize);
            config.setChannelCount(CHANNELS as isize);
            config.setCaptureMicrophone(mic);
        }

        let sink = match spec.target {
            Target::Mp4 { bit_rate } => Sink::Mp4(Writer::create(
                &spec.path,
                &Encoding {
                    size: spec.size,
                    fps: spec.fps,
                    bit_rate,
                    system,
                    mic,
                },
            )?),
            Target::Gif => {
                let file = File::create(&spec.path)
                    .with_context(|| format!("cannot create {}", spec.path.display()))?;
                Sink::Gif(GifSink {
                    writer: Some(GifWriter::new(
                        BufWriter::new(file),
                        spec.size.0,
                        spec.size.1,
                    )?),
                    failed: None,
                })
            }
        };
        let output = Output::new(sink, on_end);
        let stream = unsafe {
            SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filter,
                &config,
                Some(ProtocolObject::from_ref(&*output)),
            )
        };
        let queue = DispatchQueue::new("dev.screepy.Screepy.stream", None);
        let sink = ProtocolObject::from_ref(&*output);
        let mut kinds = vec![SCStreamOutputType::Screen];
        if system {
            kinds.push(SCStreamOutputType::Audio);
        }
        if mic {
            kinds.push(SCStreamOutputType::Microphone);
        }
        for kind in kinds {
            unsafe {
                stream.addStreamOutput_type_sampleHandlerQueue_error(sink, kind, Some(&queue))
            }
            .map_err(|e| anyhow!("cannot attach the output: {}", e.localizedDescription()))?;
        }

        let (tx, rx) = mpsc::channel();
        let started = RcBlock::new(move |error: *mut NSError| {
            let _ = tx.send(describe(error));
        });
        unsafe { stream.startCaptureWithCompletionHandler(Some(&started)) };
        if let Some(why) = wait(&rx, "start capture")? {
            return Err(anyhow!("cannot start the stream: {why}"));
        }
        Ok(Stream { stream, output })
    }

    pub fn set_mic(&self, on: bool) {
        self.output.ivars().muted.store(!on, Ordering::Relaxed);
    }

    pub fn stop(self) -> Result<Recorded> {
        let (tx, rx) = mpsc::channel();
        let stopped = RcBlock::new(move |error: *mut NSError| {
            let _ = tx.send(describe(error));
        });
        unsafe { self.stream.stopCaptureWithCompletionHandler(Some(&stopped)) };
        match wait(&rx, "stop capture") {
            Ok(None) => {}
            Ok(Some(why)) => screepy_core::log_warn!("the stream stopped with an error: {why}"),
            Err(e) => screepy_core::log_warn!("{e:#}"),
        }
        let (sink, first, last, gif_frames) = {
            let mut state = self
                .output
                .ivars()
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            (
                state.sink.take(),
                state.first,
                state.last.take().map(|c| c.0),
                state.gif_frames,
            )
        };
        let millis = match (first, last) {
            (Some(first), Some(last)) => {
                ((unsafe { last.seconds() } - first).max(0.0) * 1000.0).round() as u64
            }
            _ => 0,
        };
        match sink.context("the stream has no writer")? {
            Sink::Mp4(writer) => {
                let written = writer.finish(last)?;
                Ok(Recorded {
                    frames: written.frames,
                    dropped: written.dropped,
                    audio: written.audio,
                    mic: written.mic,
                    millis,
                })
            }
            Sink::Gif(gif) => {
                if gif_frames == 0 {
                    bail!("no frame arrived, nothing was written");
                }
                let frames = gif.finish(millis)?;
                Ok(Recorded {
                    frames,
                    millis,
                    ..Recorded::default()
                })
            }
        }
    }
}

// ---- the one recording

static LIVE: Mutex<Option<Carry<Stream>>> = Mutex::new(None);

pub fn start(spec: &RecordSpec, on_end: fn()) -> Result<()> {
    let mut live = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
    if live.is_some() {
        bail!("a recording is already running");
    }
    *live = Some(Carry(Stream::start(spec, on_end)?));
    Ok(())
}

pub fn set_mic(on: bool) {
    if let Some(Carry(stream)) = LIVE.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        stream.set_mic(on);
    }
}

pub fn stop() -> Result<Recorded> {
    let live = LIVE.lock().unwrap_or_else(PoisonError::into_inner).take();
    let Carry(stream) = live.context("no recording is running")?;
    stream.stop()
}

// ---- repeated captures of one rectangle

struct Region {
    filter: Retained<SCContentFilter>,
    config: Retained<SCStreamConfiguration>,
}

static REGION: Mutex<Option<Carry<Region>>> = Mutex::new(None);

pub fn open_region(display: u32, source: &Rect, size: (u32, u32), hide: &[isize]) -> Result<()> {
    let filter = capture::filter_without(display, hide)?;
    let config = configuration(source, size);
    unsafe { config.setShowsCursor(false) };
    *REGION.lock().unwrap_or_else(PoisonError::into_inner) = Some(Carry(Region { filter, config }));
    Ok(())
}

pub fn grab_region() -> Result<RgbaImage> {
    let (filter, config) = {
        let region = REGION.lock().unwrap_or_else(PoisonError::into_inner);
        let Carry(region) = region.as_ref().context("no region is open")?;
        (region.filter.clone(), region.config.clone())
    };
    let (tx, rx) = mpsc::channel();
    let handler = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        let converted = match unsafe { image.as_ref() } {
            Some(image) => capture::rgba(image).map_err(|e| format!("{e:#}")),
            None => Err(describe(error).unwrap_or_else(|| "no image".into())),
        };
        let _ = tx.send(converted);
    });
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&handler),
        );
    }
    wait(&rx, "region screenshot")?.map_err(|e| anyhow!("cannot capture the area: {e}"))
}

pub fn close_region() {
    REGION.lock().unwrap_or_else(PoisonError::into_inner).take();
}
