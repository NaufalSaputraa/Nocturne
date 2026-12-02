use rusty_aac::AacDecoder as ExtendedAac;
use symphonia::core::audio::{
    AsAudioBufferRef as _, AudioBuffer, AudioBufferRef, Channels, Signal as _, SignalSpec,
};
use symphonia::core::codecs::{
    CodecDescriptor, CodecParameters, Decoder, DecoderOptions, FinalizeResult, CODEC_TYPE_AAC,
};
use symphonia::core::errors::{Error, Result};
use symphonia::core::formats::Packet;
use symphonia::core::support_codec;
use symphonia::default::codecs::AacDecoder as PlainAac;

const HE_AAC_FRAMES: u64 = 2048;

/// Symphonia AAC decoder routing HE-AAC (SBR / Parametric Stereo) to `rusty_aac`
/// and standard AAC-LC streams to Symphonia's built-in AAC decoder.
pub struct Aac(Inner);

enum Inner {
    Plain(Box<PlainAac>),
    Extended(Box<SbrDecoder>),
}

struct SbrDecoder {
    decoder: ExtendedAac,
    config: Vec<u8>,
    params: CodecParameters,
    buffer: AudioBuffer<f32>,
}

impl Decoder for Aac {
    fn try_new(params: &CodecParameters, options: &DecoderOptions) -> Result<Self> {
        match SbrDecoder::new(params) {
            Some(sbr) => Ok(Self(Inner::Extended(Box::new(sbr)))),
            None => {
                PlainAac::try_new(params, options).map(|plain| Self(Inner::Plain(Box::new(plain))))
            }
        }
    }

    fn supported_codecs() -> &'static [CodecDescriptor] {
        &[support_codec!(
            CODEC_TYPE_AAC,
            "aac",
            "Advanced Audio Coding"
        )]
    }

    fn reset(&mut self) {
        match &mut self.0 {
            Inner::Plain(plain) => plain.reset(),
            Inner::Extended(sbr) => sbr.reset(),
        }
    }

    fn codec_params(&self) -> &CodecParameters {
        match &self.0 {
            Inner::Plain(plain) => plain.codec_params(),
            Inner::Extended(sbr) => &sbr.params,
        }
    }

    fn decode(&mut self, packet: &Packet) -> Result<AudioBufferRef<'_>> {
        match &mut self.0 {
            Inner::Plain(plain) => plain.decode(packet),
            Inner::Extended(sbr) => sbr.decode(packet),
        }
    }

    fn finalize(&mut self) -> FinalizeResult {
        match &mut self.0 {
            Inner::Plain(plain) => plain.finalize(),
            Inner::Extended(_) => FinalizeResult::default(),
        }
    }

    fn last_decoded(&self) -> AudioBufferRef<'_> {
        match &self.0 {
            Inner::Plain(plain) => plain.last_decoded(),
            Inner::Extended(sbr) => sbr.buffer.as_audio_buffer_ref(),
        }
    }
}

impl SbrDecoder {
    fn new(params: &CodecParameters) -> Option<Self> {
        if params.codec != CODEC_TYPE_AAC {
            return None;
        }
        let config = params.extra_data.as_deref()?.to_vec();
        let decoder = ExtendedAac::with_config_bytes(&config).ok()?;
        let sbr = decoder.sbr_config().filter(|sbr| sbr.sbr_present)?;
        let count = if sbr.ps_present {
            2
        } else {
            params.channels.map_or(2, Channels::count)
        };
        let channels = match count {
            1 => Channels::FRONT_LEFT,
            2 => Channels::FRONT_LEFT | Channels::FRONT_RIGHT,
            _ => return None,
        };
        let spec = SignalSpec::new(sbr.output_sample_rate, channels);
        let mut updated_params = params.clone();
        updated_params
            .with_sample_rate(sbr.output_sample_rate)
            .with_channels(channels)
            .with_max_frames_per_packet(HE_AAC_FRAMES);
        Some(Self {
            decoder,
            config,
            params: updated_params,
            buffer: AudioBuffer::new(HE_AAC_FRAMES, spec),
        })
    }

    fn decode(&mut self, packet: &Packet) -> Result<AudioBufferRef<'_>> {
        self.buffer.clear();
        let frame = match self.decoder.decode(packet.buf(), None) {
            Ok(frame) => frame,
            Err(rusty_aac::Error::Again) => return Ok(self.buffer.as_audio_buffer_ref()),
            Err(_) => return Err(Error::DecodeError("he-aac packet decode failed")),
        };
        let channels = self.buffer.spec().channels.count();
        if usize::from(frame.channels) != channels {
            return Err(Error::DecodeError("he-aac packet changed channel count"));
        }
        let frames = frame.frames();
        if frames as u64 > self.buffer.capacity() as u64 {
            self.buffer = AudioBuffer::new(frames as u64, *self.buffer.spec());
        }
        self.buffer.render_reserved(Some(frames));
        for ch in 0..channels {
            let plane = self.buffer.chan_mut(ch);
            for (idx, dst) in plane.iter_mut().enumerate() {
                *dst = frame.samples[idx * channels + ch];
            }
        }
        Ok(self.buffer.as_audio_buffer_ref())
    }

    fn reset(&mut self) {
        if let Ok(decoder) = ExtendedAac::with_config_bytes(&self.config) {
            self.decoder = decoder;
        }
    }
}
