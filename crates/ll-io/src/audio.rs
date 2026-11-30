//! Audio for sound-wave pieces (PLAN §4a, M2p): a voice memo or song
//! decoded to its loudness over time.
//!
//! - **Formats:** M4A/AAC (iPhone voice memos), Opus in Ogg (WhatsApp), MP3
//!   and WAV, decoded in pure Rust (Symphonia, with `symphonia-opus` for
//!   Opus).
//! - **What's kept:** channels are mixed to mono, and only the mean square
//!   of each millisecond is kept, enough for bars of 10 ms or more, so a
//!   five-minute song stays small.

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// A decoded recording's loudness.
#[derive(Clone, Debug, PartialEq)]
pub struct Loudness {
    /// The mean square (of samples in −1…1) of each millisecond, in order.
    pub mean_square_ms: Vec<f32>,
    /// The sample rate it was decoded at, Hz.
    pub rate: u32,
}

impl Loudness {
    /// The recording's length, s.
    #[must_use]
    pub fn seconds(&self) -> f64 {
        f64::from(u32::try_from(self.mean_square_ms.len()).unwrap_or(u32::MAX)) / 1_000.0
    }

    /// The RMS of each of `n` equal windows of `from_s`..`to_s` (clamped to
    /// the recording), 0…1.
    #[must_use]
    pub fn windows(&self, n: usize, from_s: f64, to_s: f64) -> Vec<f32> {
        let len = self.mean_square_ms.len();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "ms, clamped"
        )]
        let ms = |s: f64| ((s.max(0.0) * 1_000.0).round() as usize).min(len);
        let (a, b) = (ms(from_s), ms(to_s));
        if n == 0 || b <= a {
            return vec![0.0; n];
        }
        (0..n)
            .map(|k| {
                let (s, e) = (
                    a + (b - a) * k / n,
                    (a + (b - a) * (k + 1) / n).max(a + (b - a) * k / n + 1),
                );
                let w = &self.mean_square_ms[s..e.min(b)];
                if w.is_empty() {
                    return 0.0;
                }
                #[expect(clippy::cast_precision_loss, reason = "a window's length")]
                let mean = w.iter().sum::<f32>() / w.len() as f32;
                mean.sqrt()
            })
            .collect()
    }
}

/// Why a recording couldn't be read.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    /// Not a format this build reads.
    #[error("couldn't read this audio ({0}); use M4A, Opus, MP3 or WAV")]
    Unsupported(String),
    /// The file is damaged.
    #[error("the audio is damaged or cut short: {0}")]
    Damaged(String),
    /// No sound in it.
    #[error("the recording is silent or empty")]
    Empty,
}

/// Decodes `bytes` (a file's contents; `extension` such as "m4a" helps
/// pick the format) to its loudness.
///
/// # Errors
/// An unsupported or damaged file, or one with no sound.
pub fn decode(bytes: Vec<u8>, extension: Option<&str>) -> Result<Loudness, AudioError> {
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    codecs.register_audio_decoder_at_tier::<symphonia_opus::OpusDecoder>(Tier::Fallback);
    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = extension {
        hint.with_extension(e);
    }
    let unsupported = |e: symphonia::core::errors::Error| AudioError::Unsupported(e.to_string());
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(unsupported)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| AudioError::Unsupported("no audio track".to_owned()))?;
    let id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| AudioError::Unsupported("no audio codec".to_owned()))?
        .clone();
    let mut decoder = codecs
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(unsupported)?;
    let (mut out, mut acc, mut count) = (Vec::new(), 0.0_f64, 0_u32);
    let mut rate = 0_u32;
    let mut buf: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            // A file cut short at the end: keep what was read.
            Err(symphonia::core::errors::Error::IoError(e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(e) => return Err(AudioError::Damaged(e.to_string())),
        };
        if packet.track_id != id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            // One bad packet: skip it, as players do.
            Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
            Err(e) => return Err(AudioError::Damaged(e.to_string())),
        };
        let spec = decoded.spec();
        rate = spec.rate();
        let ch = spec.channels().count().max(1);
        buf.clear();
        decoded.copy_to_vec_interleaved(&mut buf);
        let per_ms = (rate / 1_000).max(1);
        for frame in buf.chunks_exact(ch) {
            #[expect(clippy::cast_precision_loss, reason = "a channel count")]
            let m = frame.iter().sum::<f32>() / ch as f32;
            acc += f64::from(m) * f64::from(m);
            count += 1;
            if count == per_ms {
                #[expect(clippy::cast_possible_truncation, reason = "a mean square, 0…1")]
                out.push((acc / f64::from(count)) as f32);
                (acc, count) = (0.0, 0);
            }
        }
    }
    if out.is_empty() || out.iter().all(|v| *v < 1e-10) {
        return Err(AudioError::Empty);
    }
    Ok(Loudness {
        mean_square_ms: out,
        rate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16-bit mono WAV: `f(t)` sampled at `rate` for `seconds`.
    fn wav(rate: u32, seconds: f64, f: impl Fn(f64) -> f64) -> Vec<u8> {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a test tone"
        )]
        let n = (f64::from(rate) * seconds) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + 2 * n).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16_u32.to_le_bytes());
        b.extend_from_slice(&1_u16.to_le_bytes());
        b.extend_from_slice(&1_u16.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&2_u16.to_le_bytes());
        b.extend_from_slice(&16_u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(2 * n).to_le_bytes());
        for i in 0..n {
            let t = f64::from(i) / f64::from(rate);
            #[expect(clippy::cast_possible_truncation, reason = "a 16-bit sample")]
            let s = (f(t).clamp(-1.0, 1.0) * 32_767.0) as i16;
            b.extend_from_slice(&s.to_le_bytes());
        }
        b
    }

    #[test]
    fn a_wav_decodes_to_its_loudness() {
        // 1 s of silence, then 1 s of a full-scale 440 Hz sine.
        let b = wav(48_000, 2.0, |t| {
            if t < 1.0 {
                0.0
            } else {
                libm::sin(2.0 * core::f64::consts::PI * 440.0 * t)
            }
        });
        let l = decode(b, Some("wav")).unwrap();
        assert_eq!(l.rate, 48_000);
        assert!((l.seconds() - 2.0).abs() < 0.01, "{}", l.seconds());
        let w = l.windows(2, 0.0, 2.0);
        // A sine's RMS is 1/√2.
        assert!(
            w[0] < 0.01 && (w[1] - core::f32::consts::FRAC_1_SQRT_2).abs() < 0.01,
            "{w:?}"
        );
        // A trim range picks the loud half.
        let t = l.windows(4, 1.0, 2.0);
        assert!(t.iter().all(|v| *v > 0.69), "{t:?}");
    }

    #[test]
    fn silence_and_junk_are_refused() {
        assert!(matches!(
            decode(wav(8_000, 0.5, |_| 0.0), Some("wav")),
            Err(AudioError::Empty)
        ));
        assert!(matches!(
            decode(b"not audio at all".to_vec(), None),
            Err(AudioError::Unsupported(_))
        ));
    }

    /// The fixtures' tone: 0.8·|sin 2π·1.25t|·sin 2π·220t between 0.5 and 9 s,
    /// delayed by `delay` s. Its RMS over each of `n` windows of 10 s.
    fn expected(n: usize, delay: f64) -> Vec<f64> {
        (0..n)
            .map(|k| {
                let (a, b) = (10.0 * k as f64 / n as f64, 10.0 * (k + 1) as f64 / n as f64);
                let steps = 5_000;
                let mut acc = 0.0;
                for i in 0..steps {
                    let t = a + (b - a) * (f64::from(i) + 0.5) / f64::from(steps) - delay;
                    let v = if (0.5..9.0).contains(&t) {
                        0.8 * libm::fabs(libm::sin(2.0 * core::f64::consts::PI * 1.25 * t))
                            * libm::sin(2.0 * core::f64::consts::PI * 220.0 * t)
                    } else {
                        0.0
                    };
                    acc += v * v;
                }
                libm::sqrt(acc / f64::from(steps))
            })
            .collect()
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "reads the committed fixtures")]
    fn m4a_opus_and_mp3_voice_memos_match_their_tone() {
        for name in ["memo.m4a", "memo.opus", "memo.mp3"] {
            let path = format!("{}/../../fixtures/audio/{name}", env!("CARGO_MANIFEST_DIR"));
            let bytes = std::fs::read(&path).unwrap();
            let ext = name.rsplit('.').next();
            let l = decode(bytes, ext).unwrap_or_else(|e| panic!("{name}: {e}"));
            // Encoders pad the start and end by a few tens of ms.
            assert!(
                (l.seconds() - 10.0).abs() < 0.1,
                "{name}: {} s",
                l.seconds()
            );
            let got = l.windows(40, 0.0, 10.0);
            // The best single delay, 0–80 ms (AAC keeps its encoder's
            // priming, about 65 ms; Opus and MP3 trim theirs).
            let (worst, delay) = (0..=16)
                .map(|d| {
                    let delay = f64::from(d) * 0.005;
                    let w = got
                        .iter()
                        .zip(expected(40, delay))
                        .map(|(g, w)| (f64::from(*g) - w).abs())
                        .fold(0.0_f64, f64::max);
                    (w, delay)
                })
                .fold((f64::MAX, 0.0), |m, x| if x.0 < m.0 { x } else { m });
            assert!(
                worst < 0.05,
                "{name}: off by {worst:.3} at best (delay {delay} s)"
            );
            if name != "memo.m4a" {
                assert!(delay <= 0.02, "{name}: delayed {delay} s");
            }
        }
    }
}
