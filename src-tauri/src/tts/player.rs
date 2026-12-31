use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};

use super::service::TtsNotifier;

pub enum PlayerCommand {
    Play { wav: Vec<u8>, volume: f32 },
    Stop,
    SetVolume(f32),
    Shutdown,
}

pub struct PlayerHandle {
    pub tx: mpsc::Sender<PlayerCommand>,
    join: JoinHandle<()>,
}

impl PlayerHandle {
    pub fn stop(&self) {
        let _ = self.tx.send(PlayerCommand::Stop);
    }

    pub fn shutdown(self) {
        let _ = self.tx.send(PlayerCommand::Shutdown);
        let _ = self.join.join();
    }
}

pub fn spawn_player(
    speaking: Arc<AtomicBool>,
    notifier: Arc<dyn TtsNotifier>,
) -> Result<PlayerHandle, String> {
    let (tx, rx) = mpsc::channel::<PlayerCommand>();
    let join = thread::Builder::new()
        .name("live-trans-tts-player".to_string())
        .spawn(move || {
            let mut output: Option<(OutputStream, OutputStreamHandle)> = None;
            let mut sink: Option<Sink> = None;
            let mut speaking_now = false;

            let set_speaking = |value: bool, speaking: &Arc<AtomicBool>, speaking_now: &mut bool| {
                if *speaking_now != value {
                    *speaking_now = value;
                    speaking.store(value, Ordering::SeqCst);
                    notifier.speaking_changed(value);
                }
            };

            loop {
                match rx.recv_timeout(Duration::from_millis(40)) {
                    Ok(PlayerCommand::Play { wav, volume }) => {
                        if output.is_none() {
                            match OutputStream::try_default() {
                                Ok(pair) => output = Some(pair),
                                Err(err) => {
                                    notifier.error(format!(
                                        "TTS audio output could not be opened: {err}"
                                    ));
                                    continue;
                                }
                            }
                        }
                        if sink.is_none() {
                            match Sink::try_new(&output.as_ref().unwrap().1) {
                                Ok(new_sink) => sink = Some(new_sink),
                                Err(err) => {
                                    notifier.error(format!(
                                        "TTS audio output could not be started: {err}"
                                    ));
                                    continue;
                                }
                            }
                        }
                        match Decoder::new(Cursor::new(wav)) {
                            Ok(source) => {
                                if let Some(active_sink) = sink.as_ref() {
                                    active_sink.set_volume(volume.clamp(0.0, 1.0));
                                    active_sink.append(source);
                                    set_speaking(true, &speaking, &mut speaking_now);
                                }
                            }
                            Err(err) => {
                                notifier.error(format!("TTS returned audio that could not be decoded: {err}"));
                            }
                        }
                    }
                    Ok(PlayerCommand::Stop) => {
                        if let Some(active_sink) = sink.take() {
                            active_sink.stop();
                        }
                        set_speaking(false, &speaking, &mut speaking_now);
                    }
                    Ok(PlayerCommand::SetVolume(volume)) => {
                        if let Some(active_sink) = sink.as_ref() {
                            active_sink.set_volume(volume.clamp(0.0, 1.0));
                        }
                    }
                    Ok(PlayerCommand::Shutdown) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        if let Some(active_sink) = sink.as_ref() {
                            if active_sink.empty() {
                                set_speaking(false, &speaking, &mut speaking_now);
                            }
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
            if let Some(active_sink) = sink.take() {
                active_sink.stop();
            }
            speaking.store(false, Ordering::SeqCst);
        })
        .map_err(|e| format!("Cannot start TTS playback thread: {e}"))?;
    Ok(PlayerHandle { tx, join })
}
