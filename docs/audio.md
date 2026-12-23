# Music and sample editing

Run the commands from the Studio tools folder with the Python environment used
for asset preparation. Set `ROOT` to a private US Studio project containing
`work/t1-extracted` and `work/t2-prepared`. Each command writes to a new file or
folder. Keep the disc, samples and cooked packs private.

## Find the sound that actually plays

Open **Music** on the Studio server. Search the cue name, archive or game sound
ID. The piano roll shows MIDI channels in different colors. Click a note to see
its channel, program and matching sample zones. The sample selector follows the
first zone. Use **Listen** to isolate it or **Audio** to open its recording.
**Reference audio** opens the recording of the canonical cue.

The US catalog has 289 playable cues across 119 archives. There are 121 reference
recordings and 168 aliases. Every alias has the same expanded MIDI as its
reference. For 117 cues, comparing the SoundFont sample and instrument sections
against the reference found different bytes. This does not imply every note
sounds different. Select the actual archive when editing an alias.

| Data | Meaning |
| --- | --- |
| `audio:music:DEMO#0` | Opening in `BIN/ETC/DEMO.EMI`, sequence slot 0. Its reference is `audio:music:BGMOPN#0`. |
| EMI type 10 | The extracted `1.seq` is a Sony SEP package with four zero-based slots. The catalog excludes silent placeholders. Each slot contains an initial tempo, a timebase and an event stream. |
| EMI types 6 and 7 | The VAB instrument header (`.vh`) and sample body (`.vb`) share the sequence entry's load argument. For DEMO these are entries 0 and 2. |
| MIDI + SF2 | The native events expand to format-0 MIDI. A program and key select instrument zones in the archive's own SoundFont. This is separate from the rendered WAV. |
| `audio:bank:etc_demo_slot0#6` | Bank from header entry 0, sample 6. The WAV is `audio/banks/etc_demo_slot0/samples/vag006.wav` under the prepared folder. Sample numbering starts at 1 and can have gaps. |

To rebuild the browser page in a fresh staging directory, run the following
command. The page uses the server's existing prepared media routes.

```sh
python -m studio music "$ROOT" preview/music
```

The catalog checks the extracted package against the disc and compares its
expanded SMF byte for byte with the extracted and prepared MIDI for each cue.
The US data also passed a separate comparison of all 1,793 music-bank SF2 sample
regions against their prepared mono PCM files.

## Rehearse locally

Use **Play**, click empty space to seek and switch between the bank and
oscillator voices. Select a channel to change its patch, mute or solo. Edit
pitch, velocity, start tick and length with **Apply note**. The pitch display
uses C4 for MIDI key 60. The tempo control is a percentage of the source timing.
In **Mix**, add a local WAV or FLAC backing track to check the arrangement.
Playback speed changes the pitch of the backing audio. The backing track and
synth voice stay outside the exported MIDI. **Export mix WAV** includes both
in a 32 kHz stereo rehearsal recording.

Studio prepares the open cue in short steps and reuses the result for
playback, seeking and WAV export. Cues up to three minutes start preparing
when opened. Longer cues start on **Play**. **Cancel** or **Stop** interrupts
preparation. Dragging the timeline resumes playback after you release it if
the cue was playing. Changes to notes, instruments, tempo, channel settings
or backing audio invalidate the prepared mix.

On the web, Studio fills one reusable audio buffer in blocks before playback.
The full mix must fit in memory to keep a single gain for the whole cue.
A rehearsal can cover up to 11 minutes from the chosen start position.

To write a note, choose a channel and seek to the phrase. Choose **Grid** and
click **At playhead** to fill in the nearest start tick and one grid step of
duration. At 48 ticks per quarter note, an eighth lasts 24 ticks. You can also
enter exact ticks. Set the key and velocity, then use **Insert note**. The
editor auditions the addition and moves the playhead to it. Use a synth voice
if the instrument has no sample for the key. Two notes of the same pitch on
the same channel may touch but cannot overlap.

**Delete note** removes the selected note and its release. **Undo** and
**Redo** apply to note edits in the current MIDI. Keep at least one note.
Save MIDI before resetting, importing another score or changing cues.
These edits are for rehearsal and external MIDI tools. The in-game cooker
accepts initial tempo changes only.

Import SMF format 0 or 1 with quarter-note timing. **Export MIDI** merges tracks
into format 0 with the active channel and tempo edits. **Source MIDI** retains
the original export. **Import SF2** accepts uncompressed PCM SoundFonts with
bank-zero presets. Browser rehearsal handles key zones, tuning, pan, attenuation
and sample loops. Complex preset layers, automation, effects, PS1 envelopes and
sequence looping can sound different. Use **Replace WAV** on a selected sample
to keep its extent and loop bounds, then **Export SF2** or **Export WAV**. Export
before switching cues or reloading. The browser keeps edits in memory.

For a separate synthesizer check, install the FluidSynth command-line tool.
Omit either override to use that cue's original MIDI or bank.

```sh
python -m studio music "$ROOT" rehearsal.wav --render 'audio:music:DEMO#0' \
  --midi DEMO-0-edit.mid --sf2 etc_demo_slot0-edit.sf2
```

FluidSynth can assign channel 10 to percussion. Its output is a rehearsal WAV.
Use Enhanced to verify the native result.

## Master recordings

Run `python -m studio mastering "$ROOT" --jobs 4` to build native-rate PCM16
WAVs and 48 kHz PCM24 FLACs in `audio/masters`. Add `--holdout` for a smaller
representative set in `audio/masters/holdout`. The command needs NumPy, SciPy,
SoundFile, FFmpeg with SoXR and `metaflac` for loop markers.

For mono and stereo recordings at 37.8 or 44.1 kHz, Studio can use FFmpeg's
shared `libswresample` directly. It compares a test signal against the FFmpeg
command once per rate and channel count, including the end of the filter tail.
If the library is missing or the samples differ, Studio uses the command for
that format. Both paths use 28-bit SoXR precision and verify the decoded
WAV and FLAC samples before saving.

## Cook for Enhanced

An Enhanced build with native sequence support accepts **initial tempo edits
only** in a type-10 replacement. The pack preserves all four slots, sizes,
events, controller commands, PPQN and loop timing in ticks. Each changed tempo
must stay within 40-240 BPM. Choose one approach per archive.

```sh
python -m studio music "$ROOT" score.pk4 --score 'audio:music:DEMO#0' --bpm 115
python -m studio music "$ROOT" from-midi.pk4 --score 'audio:music:DEMO#0' \
  --midi DEMO-0-edit.mid
```

For the MIDI path, change just **Tempo** and save MIDI. The importer allows
the Studio exporter's single end marker as well as the original double marker.
A DAW that reorders events, compresses running status or adds metadata can fail
the exact check. Use `--bpm` for direct control. Other MIDI edits, custom SF2
instruments and backing tracks stay in the music tools.

To change sample audio, supply mono 44,100 Hz signed PCM16 WAV with exactly the
original frame count. A missing WAV loop marker is allowed. A supplied loop
must match the original. The cooker needs the local `build/tools/bof3` codec or
an explicit `--tool` path.

```sh
python -m studio banks "$ROOT" etc_demo_slot0-vag006.wav cooked \
  --sample-id 'audio:bank:etc_demo_slot0#6'
python -m studio banks "$ROOT" edited-banks cooked-many --granular --jobs 4
```

For batches, use `edited-banks/BANK/samples/vagNNN.wav` or the mastered
library's folder containing `index.json` and `engine/`. The cooker checks
source and edited hashes for mastered inputs. It preserves unedited samples,
native loop flags and body length, then compares decoded PCM with the target.
An accepted edit reduces squared error by more than 10%, reaches at least
24 dB signal-to-error ratio when error is nonzero and adds no clipped samples
over the target count. Check `index.json` for skipped edits. A batch with no
accepted changes produces only the report.

Launch with one selected pack, replacing the example disc path.

```sh
bof3-enhanced "/path/to/Breath of Fire III (USA).cue" --asset-pack score.pk4
bof3-enhanced "/path/to/Breath of Fire III (USA).cue" --asset-pack cooked/banks.pk4
```

Granular packs are under `cooked-many/by-bank/`. Select the bank's pack or the
combined pack. The manifest binds each original payload by SHA-256, archive
and entry. A bank edit affects all uses of that sample. Remove the launch
option to restore the disc audio.

## Checked results

- Importing all 8,330 original sample WAVs from 1,020 banks retained every
  original sample. The tested mastering pass accepted 3,407 edits in 826 banks,
  including 723 looped samples.
- In an isolated US Enhanced run, the combined bank pack and its DEMO bank alone
  produced identical boot recordings. Editing only DEMO sample 6 changed
  320,622 stereo frames. The BGMOPN bank alone had no effect on this cue.
- Changing DEMO slot 0 from about 82 to 115 BPM changed 1,698,226 stereo frames
  over 2,900 VBlanks. Removing the pack and running vanilla with or without the
  pack all produced byte-identical baseline WAVs. A separate mount check accepted
  all 119 packages containing 289 tempo edits. Playback was verified for the
  opening cue only. An attempted event-byte change failed validation.

Format references include the [Sony file format manual](https://psx.arthus.net/sdk/Psy-Q/DOCS/Devrefs/Filefrmt.pdf),
[SPU block semantics](https://psx-spx.consoledev.net/soundprocessingunitspu/)
and [Standard MIDI Files](https://midi.org/standard-midi-files).
