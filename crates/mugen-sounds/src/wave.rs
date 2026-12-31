//! WAV files holding 8-bit or 16-bit PCM, read with the `hound` crate and
//! turned into signed 16-bit samples.

use std::io::Cursor;

use hound::{SampleFormat, WavReader};

use crate::SoundError;

/// Moves an 8-bit sample into the high byte of a 16-bit one.
const EIGHT_TO_SIXTEEN_BIT_SHIFT: u32 = 8;
/// What an 8-bit sample, stored unsigned, holds for silence.
const EIGHT_BIT_SILENCE: i16 = 128;

/// Decoded PCM audio: interleaved signed 16-bit samples.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SoundSample {
    pub channels: u16,
    pub sample_rate: u32,
    pub samples: Vec<i16>,
}

impl SoundSample {
    /// Decodes a WAV file holding 8-bit or 16-bit PCM. A file that ends
    /// before its data chunk says it should gives the samples it has.
    pub fn from_wave(bytes: &[u8]) -> Result<Self, SoundError> {
        let reader = WavReader::new(Cursor::new(bytes)).map_err(unsupported_wave)?;
        let format = reader.spec();
        if format.sample_format != SampleFormat::Int {
            return Err(SoundError::UnsupportedWave("only PCM is supported"));
        }
        let count = reader.len() as usize;
        // The reader has read up to the samples. Reading them through it takes several times as
        // long, on the frame that first plays the sound.
        let start = reader.into_inner().position() as usize;
        let data = bytes.get(start..).unwrap_or_default();
        let samples = match format.bits_per_sample {
            8 => data
                .iter()
                .take(count)
                .map(|&sample| (i16::from(sample) - EIGHT_BIT_SILENCE) << EIGHT_TO_SIXTEEN_BIT_SHIFT)
                .collect(),
            16 => data
                .chunks_exact(2)
                .take(count)
                .map(|sample| i16::from_le_bytes([sample[0], sample[1]]))
                .collect(),
            _ => {
                return Err(SoundError::UnsupportedWave(
                    "only 8-bit and 16-bit samples are supported",
                ))
            }
        };
        Ok(Self {
            channels: format.channels,
            sample_rate: format.sample_rate,
            samples,
        })
    }
}

fn unsupported_wave(error: hound::Error) -> SoundError {
    SoundError::UnsupportedWave(match error {
        hound::Error::FormatError(reason) => reason,
        hound::Error::IoError(_) => "the file ends early",
        _ => "only PCM is supported",
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use hound::{WavSpec, WavWriter};

    use super::*;

    const MONO: u16 = 1;

    fn spec(sample_rate: u32, bits_per_sample: u16, sample_format: SampleFormat) -> WavSpec {
        WavSpec {
            channels: MONO,
            sample_rate,
            bits_per_sample,
            sample_format,
        }
    }

    fn write_wave<S: hound::Sample + Copy>(format: WavSpec, samples: &[S]) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        let mut writer = WavWriter::new(&mut bytes, format).unwrap();
        for &sample in samples {
            writer.write_sample(sample).unwrap();
        }
        writer.finalize().unwrap();
        bytes.into_inner()
    }

    /// A WAV file with 16-bit mono samples.
    pub fn wave_bytes(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
        write_wave(spec(sample_rate, 16, SampleFormat::Int), samples)
    }

    #[test]
    fn decodes_16_bit_pcm() {
        let sample = SoundSample::from_wave(&wave_bytes(44100, &[0, 100, -100])).unwrap();
        assert_eq!(sample.channels, MONO);
        assert_eq!(sample.sample_rate, 44100);
        assert_eq!(sample.samples, [0, 100, -100]);
    }

    #[test]
    fn centres_8_bit_pcm() {
        let bytes = write_wave(spec(11025, 8, SampleFormat::Int), &[0i8, -128, 127]);
        let sample = SoundSample::from_wave(&bytes).unwrap();
        assert_eq!(sample.samples, [0, -32768, 127 << 8]);
    }

    #[test]
    fn keeps_the_samples_of_a_file_that_ends_early() {
        let mut bytes = wave_bytes(11025, &[1, 2, 3]);
        bytes.truncate(bytes.len() - size_of::<i16>());
        assert_eq!(SoundSample::from_wave(&bytes).unwrap().samples, [1, 2]);
    }

    #[test]
    fn rejects_samples_that_are_not_8_or_16_bit_pcm() {
        let wide = write_wave(spec(11025, 24, SampleFormat::Int), &[1i32]);
        let float = write_wave(spec(11025, 32, SampleFormat::Float), &[0.5f32]);
        for bytes in [wide, float] {
            assert!(matches!(
                SoundSample::from_wave(&bytes),
                Err(SoundError::UnsupportedWave(_))
            ));
        }
    }

    #[test]
    fn rejects_bytes_that_are_not_a_wave_file() {
        assert!(matches!(
            SoundSample::from_wave(b"not a wave file"),
            Err(SoundError::UnsupportedWave(_))
        ));
    }
}
