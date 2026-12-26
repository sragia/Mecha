//! What `C_VoiceChat.SpeakText` makes the client say. Texts are spoken one after the other, except those that may
//! overlap, and addons hear when each one starts and ends. The events are documented; INFERRED is how long a text takes
//! in a client without sound, from the usual 15 letters a second.

use super::state::SimState;
use crate::c_api::c_voice_chat_speak::SpeakTextRequest;
use crate::event::{Event, EventArg};
use crate::sound::SoundChannel;
use crate::sound::mix::voice_speed;
use std::time::{Duration, Instant};

const LETTERS_A_SECOND: f64 = 15.0;

#[derive(Default)]
pub struct Speech {
    last_id: u32,
    texts: Vec<Text>,
}

struct Text {
    id: u32,
    request: SpeakTextRequest,
    /// When it was asked for, or a text before it ended.
    ready: Instant,
    spoken: Option<Spoken>,
}

struct Spoken {
    ends: Instant,
    /// The sound of the window that says it.
    sound: Option<u32>,
}

impl SimState {
    pub(crate) fn speak(&mut self, request: SpeakTextRequest) {
        self.speech.last_id += 1;
        let text = Text {
            id: self.speech.last_id,
            request,
            ready: self.clock_now(),
            spoken: None,
        };
        self.speech.texts.push(text);
    }

    /// Blizzard's TextToSpeechFrame.lua: "Purged utterances never signal VOICE_CHAT_TTS_PLAYBACK_FINISHED".
    pub(crate) fn stop_speaking(&mut self) {
        for text in std::mem::take(&mut self.speech.texts) {
            if let (Some(sound), Some(manager)) = (
                text.spoken.and_then(|spoken| spoken.sound),
                self.sound_manager.as_mut(),
            ) {
                manager.stop_sound(sound);
            }
        }
    }

    /// Queue the events of the texts that ended or started since the last call.
    pub(crate) fn advance_speech(&mut self) {
        let now = self.clock_now();
        while self.end_next_text(now) || self.start_next_text(now) {}
    }

    fn end_next_text(&mut self, now: Instant) -> bool {
        let Some(index) =
            (0..self.speech.texts.len()).find(|&index| self.text_has_ended(index, now))
        else {
            return false;
        };
        let text = self.speech.texts.remove(index);
        let ended = text.spoken.map_or(now, |spoken| spoken.ends.min(now));
        for waiting in &mut self.speech.texts {
            waiting.ready = waiting.ready.max(ended);
        }
        self.signal_speech("VOICE_CHAT_TTS_PLAYBACK_FINISHED", text.id);
        true
    }

    fn text_has_ended(&mut self, index: usize, now: Instant) -> bool {
        let Some(spoken) = &self.speech.texts[index].spoken else {
            return false;
        };
        match (spoken.sound, self.sound_manager.as_mut()) {
            (Some(sound), Some(manager)) => {
                let gain = self.host_sound.gain(SoundChannel::Master, &self.cvars);
                !manager.is_speaking(sound, gain)
            }
            _ => spoken.ends <= now,
        }
    }

    fn start_next_text(&mut self, now: Instant) -> bool {
        let speaking = self.speech.texts.iter().any(|text| text.spoken.is_some());
        let next = self.speech.texts.iter_mut().find(|text| {
            text.spoken.is_none() && text.ready <= now && (text.request.overlap || !speaking)
        });
        let Some(text) = next else {
            return false;
        };
        let request = &text.request;
        let letters = request.text.chars().count() as f64;
        let seconds = 0.3 + letters / LETTERS_A_SECOND / voice_speed(request.rate);
        let manager = self
            .sound_manager
            .as_mut()
            .filter(|_| !self.host_sound.muted);
        text.spoken = Some(Spoken {
            ends: text.ready + Duration::from_secs_f64(seconds),
            sound: manager.and_then(|manager| {
                let volume = (request.volume / 100.0).clamp(0.0, 1.0) as f32;
                manager.speak(&request.text, request.voice_id as i32, request.rate, volume)
            }),
        });
        let id = text.id;
        self.signal_speech("VOICE_CHAT_TTS_PLAYBACK_STARTED", id);
        true
    }

    fn signal_speech(&mut self, name: &str, id: u32) {
        self.events.push(Event {
            name: name.to_string(),
            args: vec![EventArg::Number(f64::from(id))],
        });
    }
}
