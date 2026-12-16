use std::path::Path;

use anyhow::{Result, anyhow};
use objc2::rc::Retained;
use objc2::{AllocAnyThread, msg_send};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSRange, NSString, NSURL};
use objc2_vision::{
    VNBarcodeSymbologyQR, VNDetectBarcodesRequest, VNImageRequestHandler, VNRecognizeTextRequest,
    VNRecognizedText, VNRectangleObservation, VNRequest, VNRequestTextRecognitionLevel,
};
use screepy_core::ocr::vision::{Seen, Unit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Accurate,
    Fast,
}

impl Level {
    fn native(self) -> VNRequestTextRecognitionLevel {
        match self {
            Level::Accurate => VNRequestTextRecognitionLevel::Accurate,
            Level::Fast => VNRequestTextRecognitionLevel::Fast,
        }
    }
}

pub fn supported_languages(level: Level) -> Result<Vec<String>> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(level.native());
    let list = unsafe { request.supportedRecognitionLanguagesAndReturnError() }
        .map_err(|e| anyhow!("cannot list the languages: {}", e.localizedDescription()))?;
    Ok(list.iter().map(|l| l.to_string()).collect())
}

fn handler(image: &Path) -> Retained<VNImageRequestHandler> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&image.to_string_lossy()));
    unsafe {
        VNImageRequestHandler::initWithURL_options(
            VNImageRequestHandler::alloc(),
            &url,
            &NSDictionary::new(),
        )
    }
}

fn unit(observation: &VNRectangleObservation) -> Unit {
    let b = unsafe { observation.boundingBox() };
    [b.origin.x, b.origin.y, b.size.width, b.size.height]
}

fn word_box(text: &VNRecognizedText, start: usize, len: usize) -> Option<Unit> {
    let range = NSRange::new(start, len);
    let found: Result<Retained<VNRectangleObservation>, Retained<NSError>> =
        unsafe { msg_send![text, boundingBoxForRange: range, error: _] };
    found.ok().map(|o| unit(&o))
}

fn word_boxes(best: &VNRecognizedText, text: &str) -> Vec<Option<Unit>> {
    let mut out = Vec::new();
    let mut at = 0usize;
    let mut start = None;
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_whitespace() {
            if let Some(from) = start.take() {
                out.push(word_box(best, from, at - from));
            }
        } else if start.is_none() {
            start = Some(at);
        }
        at += c.len_utf16();
    }
    out
}

pub fn recognise(image: &Path, languages: &[String]) -> Result<Vec<Seen>> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(Level::Accurate.native());
    request.setUsesLanguageCorrection(true);
    if !languages.is_empty() {
        let codes: Vec<Retained<NSString>> =
            languages.iter().map(|l| NSString::from_str(l)).collect();
        request.setRecognitionLanguages(&NSArray::from_retained_slice(&codes));
    }
    let as_request: &VNRequest = &request;
    handler(image)
        .performRequests_error(&NSArray::from_slice(&[as_request]))
        .map_err(|e| anyhow!("recognition failed: {}", e.localizedDescription()))?;
    let mut out = Vec::new();
    for line in request.results().unwrap_or_default().iter() {
        let Some(best) = line.topCandidates(1).firstObject() else {
            continue;
        };
        let text = best.string().to_string();
        let b = unsafe { line.boundingBox() };
        out.push(Seen {
            words: word_boxes(&best, &text),
            text,
            line: [b.origin.x, b.origin.y, b.size.width, b.size.height],
        });
    }
    Ok(out)
}

pub fn qr_codes(image: &Path) -> Result<Vec<String>> {
    let request = unsafe { VNDetectBarcodesRequest::new() };
    if let Some(qr) = unsafe { VNBarcodeSymbologyQR } {
        unsafe { request.setSymbologies(&NSArray::from_slice(&[qr])) };
    }
    let as_request: &VNRequest = &request;
    handler(image)
        .performRequests_error(&NSArray::from_slice(&[as_request]))
        .map_err(|e| anyhow!("the QR scan failed: {}", e.localizedDescription()))?;
    let found = unsafe { request.results() }.unwrap_or_default();
    Ok(found
        .iter()
        .filter_map(|code| unsafe { code.payloadStringValue() })
        .map(|text| text.to_string())
        .filter(|text| !text.is_empty())
        .collect())
}
