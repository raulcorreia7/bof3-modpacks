# Audio restoration trials

Keep the original recordings and the existing Studio EQ as the standard choices.
For a recording with audible steady hiss, audition the FFT filter first. It
improved recovery on all 12 controlled noise tests. A blanket denoiser risks
removing intentional sound, particularly the tails of notes and spell effects.

The optional [trial script](../studio/media/audio_trials.py) runs locally. It reads
prepared recordings and verified Studio masters, then writes a separate review
folder. It never writes game audio, replacement packs or launch settings.

## Listen to the differences

Open **Listening room** on desktop or `/app/#listening` in the browser.
Compare Original and Studio master at the same time position. Try FFT or
Wavelets for controlled hiss tests, then FlashSR for the bandwidth test if
installed. Switch A/B mid-note. **Blind A/B** randomizes and hides the two
treatments. Choose a preference or press **Reveal** to see both names.

After building audio masters, run the CPU trials from the source folder.
The editor shares the same project files on both platforms.

```sh
python3 -m studio pipeline listening --root "$ROOT"
```

To include locally installed model weights, supply `--audio-models DIR` and,
when available, `--audio-vae FILE`. Use a separate output directory for
model experiments if you have edited a previous trial. The trial generator
keeps the original source recordings and replacement packs intact.

The full pilot generated 216 matched 24-bit FLAC excerpts at 48 kHz. Open
`build/validation/audio-trials/results/review.m3u8` or audition the files in
one case folder. Start at a low playback level. Each case uses the same RMS
level and frame count across its 18 files, with a shared sample peak ceiling
of 0.95. RMS matching does not guarantee equal perceived loudness.

| Case folders | Recordings in order | What to compare |
| --- | --- | --- |
| `music-1` through `music-3` | For the Dragons, Country Living, Flight | Compare `source`, `studio` and `fft` on sustained notes and stereo ambience. Keep the loop-aware master for playback. |
| `xa-1` through `xa-3` | S_XA00 channel 0 at offsets 0, 1008 and 2304 | Compare `hiss` with `hiss-fft` on quiet passages. Check whether the background changes as the signal gets louder. |
| `sfx-1` through `sfx-3` | Battle end sample 1, battle bank slot 0 samples 5 and 7 | Compare `source`, `studio` and `sa3-codec` at the initial transient. Check the original loop markers before making any replacement. |
| `voice-1` through `voice-3` | VOICE cue 0, ThundrStrike and Mind Sword | Compare `hiss-fft` and `hiss-wavelet` against `hiss-voice-net`. Check quiet consonants and the ends of vocalizations. |

The voice examples are XA recordings too. The separate XA row covers stereo
scene cues. Short game vocalizations can include effects and background sound.

## What the pilot measured

I used the first four seconds of each recording, or the whole recording when
shorter. Sources were 44.1 kHz music and bank audio or 37.8 kHz XA. The
reference uses Studio's SoXR conversion to 48 kHz without EQ. The `studio`
file uses the corresponding excerpt of the actual full-track FLAC master,
with +0.9 dB at 2.85 kHz, −0.5 dB at 7.6 kHz and a −0.3 dBFS sample ceiling.
The script verifies source and master hashes against the mastering index.

The score is [scale-invariant signal-to-distortion ratio](https://arxiv.org/abs/1811.02508)
in dB, with one gain for all channels. Higher scores indicate a waveform closer
to the source. Phase differences count as errors. This measures fidelity to
the decoded game recording. A clean studio original was unavailable, and no
blind listener panel was run.

### Fidelity without added noise

Each cell gives the median of three excerpts. The last row covers all twelve.

| Source | Studio EQ | FFT | Wavelet | Voice RNN | General RNN | 20% voice RNN | SA3 codec |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Music | 39.0 | 30.2 | 28.5 | −3.7 | 3.1 | 30.7 | 13.0 |
| Scene XA | 36.4 | 38.2 | 34.1 | −0.3 | 4.6 | 26.5 | 8.0 |
| Bank effects | 29.9 | 29.9 | 28.1 | 0.8 | 8.6 | 31.3 | 3.6 |
| Voices | 31.4 | 31.8 | 29.3 | 16.2 | 19.1 | 30.5 | 5.6 |
| Overall | 33.2 | 30.5 | 28.8 | 0.4 | 5.9 | 30.6 | 8.3 |

On `music-1`, FFT suppressed the 9–15 kHz energy share by about 8 dB on
the unmodified recording. The Studio master shifted it by about 0.3 dB.
This illustrates why even a useful noise filter needs a reason to run.

### Recovery after adding known noise

The script adds independent white noise at 10% of linked-channel RMS before
sample-rate conversion, equivalent to a 20 dB signal-to-noise ratio at source
rate. The median after conversion was 20.2 dB. The following numbers are
median **changes** in SI-SDR relative to each noisy file. Positive is better.
The Studio column applies the same EQ recipe to the damaged excerpt.

| Source | Studio EQ | FFT | Wavelet | Voice RNN | General RNN | 20% voice RNN |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Music | −0.05 | +4.86 | +4.45 | −22.12 | −14.55 | −0.91 |
| Scene XA | −0.08 | +3.87 | +2.88 | −19.53 | −13.51 | −1.07 |
| Bank effects | −0.22 | +3.05 | +1.00 | −18.05 | −12.33 | −0.34 |
| Voices | −0.26 | +5.59 | +5.63 | −7.80 | −6.35 | +0.06 |
| Overall | −0.08 | +3.88 | +2.46 | −18.46 | −12.92 | −0.70 |

Both conventional filters improved all twelve noise trials. The 20% neural
blend improved two. Neither full-strength recurrent model improved a case.
The voice results make wavelets worth auditioning alongside FFT. Three samples
cannot establish a reliable 0.04 dB advantage. The test only covers this
specific added hiss, not clipping, clicks, reverb or XA compression artifacts.

### Reconstructing missing frequencies

A separate experiment reduced the references to 16 kHz. Conventional polyphase
resampling back to 48 kHz provided the control. [FlashSR](https://huggingface.co/YatharthS/FlashSR)
accepts 16 kHz audio and generates a 48 kHz waveform. The script follows the
[author's ONNX interface](https://github.com/ysharma3501/FlashSR), runs each
channel separately and restores relative input peaks before linked matching.

| Treatment | Median SI-SDR change from control | Median absolute error in 9–15 kHz energy share |
| --- | ---: | ---: |
| `bandlimited` | 0 dB | 39.13 dB |
| `flash` | −9.43 dB | 5.36 dB |
| `flash-high` | −0.28 dB | 9.11 dB |

The last variant adds 25% of FlashSR's output through a zero-phase 9 kHz
high-pass filter to the resampled control. FlashSR restored energy in the
missing band but missed the original waveform on every example. In the main
theme it overshot the source's high-frequency energy share by about 18 dB.
The hybrid reduced waveform error compared with full synthesis. Reserve it for
an optional repair experiment on genuinely narrow-band files. Converting
native 37.8 or 44.1 kHz masters down to 16 kHz discards existing detail.

### Implementation and research limits

- [FFmpeg's audio filters](https://ffmpeg.org/ffmpeg-filters.html) supplied
  `afftdn` with 8 dB reduction and a −36 dB noise floor, `afwtdn` with
  sigma 0.007 and `arnndn` with two [RNNoise model variants](https://github.com/GregorR/rnnoise-models).
  [RNNoise](https://github.com/xiph/rnnoise) targets speech enhancement.
  An impulse measured 1,200 samples of FFT delay, zero wavelet delay and
  480 samples of RNN delay. Padding and trimming compensate for these delays.
- [Stable Audio 3 Small SFX](https://huggingface.co/stabilityai/stable-audio-3-small-sfx)
  is a [generation model supported in ComfyUI](https://blog.comfy.org/p/stable-audio-3-day-0-support).
  I tested its local encode/decode path as a fidelity check. The CPU worker
  loaded the 244 autoencoder tensors from the existing checkpoint, used
  44.1 kHz stereo internally, fixed seed 42, padded to 4,096-frame blocks
  and restored source length and channel count. This score includes rate
  conversion and the codec. It says nothing about prompted generation.
  The trial did not run diffusion or load custom nodes.
- [AudioSR](https://arxiv.org/abs/2309.07314) is a candidate for more varied
  bandwidth gaps. Its [authors document sensitivity to cutoff patterns](https://github.com/haoheliu/versatile_audio_super_resolution).
  [Apollo](https://arxiv.org/abs/2409.08514) addresses compressed music.
  [DeepFilterNet](https://github.com/Rikorose/DeepFilterNet) targets speech.
  These were research leads only. The pilot makes no quality claims for them.
- Excerpts are for review only. A complete replacement still needs native-rate
  export, exact frame counts, loop checks, track mapping and in-game playback.
  Reported peaks are sample peaks. No true-peak or integrated loudness claim
  follows from them.

## Reproduce locally

Run from the mods directory against a project with prepared WAV files,
`audio/tracks.json` and `audio/masters/index.json`. The basic trial uses the
existing NumPy, SciPy, SoundFile and FFmpeg tools.

```sh
D=build/validation/audio-trials
/usr/bin/python -m studio audio_trials --out "$D/conventional"
/usr/bin/python -m unittest studio.tests.test_audio_trials studio.tests.test_mastering
```

For the full pilot I used an isolated environment with the host's scientific
packages. The optional model directory contains the data files
[leavened-quisling](https://raw.githubusercontent.com/GregorR/rnnoise-models/3eee541a283fd3b8f81b85b1748e3b9ccbefa04d/leavened-quisling-2018-08-31/lq.rnnn)
as `lq.rnnn`,
[marathon-prescription](https://raw.githubusercontent.com/GregorR/rnnoise-models/3eee541a283fd3b8f81b85b1748e3b9ccbefa04d/marathon-prescription-2018-08-29/mp.rnnn)
as `mp.rnnn` and the [pinned FlashSR graph](https://huggingface.co/YatharthS/FlashSR/resolve/3e19cc92e655c2e0661e6268efdade60f42fd0b8/onnx/model.onnx)
as `flash.onnx`. The script checks their SHA-256 digests and performs no
downloads. Omitting `flash.onnx` skips the bandwidth trial. Omitting
`--comfy` skips the codec. Use a trusted local ComfyUI environment with
the Small SFX safetensors checkpoint. The tested ComfyUI revision was
`4568d10471463d052ec3eea59ef8ce4c3f190805`.

```sh
D=build/validation/audio-trials
uv venv --python /usr/bin/python --system-site-packages "$D/.venv"
uv pip install --only-binary=:all: --python "$D/.venv/bin/python" onnxruntime==1.32.0
OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=3 "$D/.venv/bin/python" -m studio audio_trials \
  --models "$D/models" --comfy "$HOME/tools/state/remaster" --out "$D/results"
```

Pass `--root` for another Studio folder, `--id` repeatedly for chosen track IDs
and `--seconds` for a 0.25–12 second limit. Use a new output directory for
a different recipe. Each run writes `report.json` and `review.m3u8`.
The report records trial settings, source and model hashes, filter delays,
frame counts, channel counts, levels and per-file scores. The high-band
measure uses Welch power estimates across channels with 1,024-sample
windows. Each FLAC is decoded and checked. All 204 renders common to two
pilot runs had identical file hashes. The second run added the 12 high-band
hybrid examples.
