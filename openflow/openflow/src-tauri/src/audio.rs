use crate::asr::resample;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

pub struct Capture {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl Capture {
    pub fn list_inputs() -> Vec<String> {
        let host = cpal::default_host();
        let mut names = Vec::new();
        if let Ok(devices) = host.input_devices() {
            for d in devices {
                if let Ok(name) = d.name() {
                    names.push(name);
                }
            }
        }
        names
    }

    pub fn start(
        device_name: Option<&str>,
        on_chunk: impl Fn(Vec<f32>, f32) + Send + 'static,
    ) -> anyhow::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let device_name = device_name.map(|s| s.to_string());
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let join = thread::spawn(move || {
            if let Err(err) = run_capture(device_name.as_deref(), stop_thread, on_chunk, ready_tx) {
                log::error!("capture thread: {err}");
            }
        });
        match ready_rx.recv_timeout(std::time::Duration::from_secs(4)) {
            Ok(Ok(())) => Ok(Self {
                stop,
                join: Some(join),
            }),
            Ok(Err(err)) => {
                stop.store(true, Ordering::SeqCst);
                let _ = join.join();
                anyhow::bail!(err)
            }
            Err(_) => {
                stop.store(true, Ordering::SeqCst);
                anyhow::bail!("microphone did not start")
            }
        }
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn run_capture(
    device_name: Option<&str>,
    stop: Arc<AtomicBool>,
    on_chunk: impl Fn(Vec<f32>, f32) + Send + 'static,
    ready: mpsc::Sender<Result<(), String>>,
) -> anyhow::Result<()> {
    let host = cpal::default_host();
    let device = if let Some(name) = device_name {
        host.input_devices()?
            .find(|d| d.name().ok().as_deref() == Some(name))
            .or_else(|| host.default_input_device())
    } else {
        host.default_input_device()
    }
    .ok_or_else(|| anyhow::anyhow!("no microphone found"))?;

    let config = device.default_input_config()?;
    let sample_rate = config.sample_rate().0;
    let channels = config.channels() as usize;
    let stop_cb = stop.clone();

    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => build_stream::<f32>(
            &device,
            &config.clone().into(),
            channels,
            sample_rate,
            stop_cb,
            on_chunk,
        )?,
        cpal::SampleFormat::I16 => build_stream::<i16>(
            &device,
            &config.clone().into(),
            channels,
            sample_rate,
            stop_cb,
            on_chunk,
        )?,
        cpal::SampleFormat::U16 => build_stream::<u16>(
            &device,
            &config.clone().into(),
            channels,
            sample_rate,
            stop_cb,
            on_chunk,
        )?,
        other => anyhow::bail!("unsupported sample format {other:?}"),
    };
    stream.play()?;
    let _ = ready.send(Ok(()));
    while !stop.load(Ordering::SeqCst) {
        thread::sleep(std::time::Duration::from_millis(30));
    }
    drop(stream);
    Ok(())
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    sample_rate: u32,
    stop: Arc<AtomicBool>,
    on_chunk: impl Fn(Vec<f32>, f32) + Send + 'static,
) -> anyhow::Result<cpal::Stream>
where
    T: cpal::Sample + cpal::SizedSample + Send + 'static,
    f32: cpal::FromSample<T>,
{
    let stream = device.build_input_stream(
        config,
        move |data: &[T], _| {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let mut mono = Vec::with_capacity(data.len() / channels.max(1));
            for frame in data.chunks(channels.max(1)) {
                let mut sum = 0.0f32;
                for s in frame {
                    sum += (*s).to_sample::<f32>();
                }
                mono.push(sum / channels.max(1) as f32);
            }
            let rms = if mono.is_empty() {
                0.0
            } else {
                (mono.iter().map(|x| x * x).sum::<f32>() / mono.len() as f32).sqrt()
            };
            let pcm = resample(&mono, sample_rate, 16_000);
            on_chunk(pcm, rms);
        },
        |err| log::error!("audio stream error: {err}"),
        None,
    )?;
    Ok(stream)
}
