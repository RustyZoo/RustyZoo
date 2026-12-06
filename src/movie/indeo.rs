//! The Indeo 5 video decoder of [`super::Frames`] (NihAV), and the conversion of its pictures to
//! RGBA. Built with the `indeo` feature.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use nihav_core::codecs::{NABufferType, NACodecInfo, NACodecTypeInfo, NADecoder, NADecoderSupport};
use nihav_core::codecs::{NAVideoBufferRef, StreamType};
use nihav_core::formats::YUV410_FORMAT;
use nihav_core::frame::{NAPacket, NAStream, NATimeInfo, NAVideoInfo};

use super::MovieError;
use crate::Framebuffer;

pub struct Decoder {
    stream: Arc<NAStream>,
    decoder: Box<dyn NADecoder + Send>,
    support: NADecoderSupport,
    last: Option<NAVideoBufferRef<u8>>,
    scale: u32,
    rate: u32,
}

impl Decoder {
    /// The decoder of a video of `width` x `height` pixels at `rate` per `scale` frames a second,
    /// or `None` when it cannot start.
    pub fn new(width: u32, height: u32, scale: u32, rate: u32) -> Option<Decoder> {
        let info = NAVideoInfo::new(width as usize, height as usize, false, YUV410_FORMAT);
        let info = NACodecInfo::new("indeo5", NACodecTypeInfo::Video(info), None);
        let stream = NAStream::new(StreamType::Video, 0, info.clone(), scale, rate, 0);
        let mut decoder = nihav_indeo::indeo5_decoder();
        let mut support = NADecoderSupport::new();
        decoder.init(&mut support, info.into_ref()).ok()?;
        Some(Decoder {
            stream: stream.into(),
            decoder,
            support,
            last: None,
            scale,
            rate,
        })
    }

    /// Decodes frame number `next` from `chunk`; a frame that carries no picture repeats the
    /// previous one.
    pub fn decode(&mut self, chunk: &[u8], next: usize) -> Result<Framebuffer, MovieError> {
        if !chunk.is_empty() {
            let time = NATimeInfo::new(Some(next as u64), None, Some(1), self.scale, self.rate);
            let packet = NAPacket::new(self.stream.clone(), time, false, chunk.to_vec());
            // The decoder is third-party code on untrusted data: a panic is an error too.
            let frame = catch_unwind(AssertUnwindSafe(|| {
                self.decoder.decode(&mut self.support, &packet)
            }))
            .map_err(|_| MovieError::Decode("the decoder failed".into()))?
            .map_err(|e| MovieError::Decode(format!("{e:?}")))?;
            if let NABufferType::Video(picture) = frame.get_buffer() {
                self.last = Some(picture);
            }
        }
        let picture = self
            .last
            .as_ref()
            .ok_or(MovieError::Decode("no picture to show yet".into()))?;
        Ok(rgba(picture))
    }
}

/// Converts a picture of three planes, the second and third at lower resolution, from limited
/// range BT.601 YUV to RGBA. Chroma is repeated over its pixels.
pub(super) fn rgba(picture: &NAVideoBufferRef<u8>) -> Framebuffer {
    let info = picture.get_info();
    let (width, height) = (info.get_width(), info.get_height());
    let data = picture.get_data();
    let plane = |p: usize| {
        let (w, h) = picture.get_dimensions(p);
        (picture.get_offset(p), picture.get_stride(p), w, h)
    };
    let (luma, u, v) = (plane(0), plane(1), plane(2));
    let mut out = Framebuffer::new(width as u32, height as u32);
    let sample = |(offset, stride, w, h): (usize, usize, usize, usize), x: usize, y: usize| {
        let (x, y) = ((x * w / width).min(w - 1), (y * h / height).min(h - 1));
        i32::from(data[offset + y * stride + x])
    };
    for (i, px) in out.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        let c = 298 * (sample(luma, x, y) - 16);
        let (d, e) = (sample(u, x, y) - 128, sample(v, x, y) - 128);
        let channel = |value: i32| ((value + 128) >> 8).clamp(0, 255) as u8;
        *px = [
            channel(c + 409 * e),
            channel(c - 100 * d - 208 * e),
            channel(c + 516 * d),
            255,
        ];
    }
    out
}
