# mugen-sounds

`mugen-sounds` reads the sound effects in a M.U.G.E.N `.snd` file and decodes them to audio samples.
Use it to take a character's hit sound out of its sound bank and pass it to your audio library.

You supply the file's bytes and the number of the sound you want. You get back its WAV bytes, or 16-bit samples with their channel count and sample rate. The crate doesn't play audio.

## Add the crate

Add this entry to your application's `Cargo.toml`.

```toml
[dependencies]
mugen-sounds = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

An `.snd` file is a bank of WAV files. A `SoundId` names each one by group and number, which M.U.G.E.N files write as `5,0`. This program opens a bank and decodes sound `5,0`.

```rust
use mugen_sounds::{SoundFile, SoundId};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bank = SoundFile::parse(bank_with_one_sound().into())?;
    assert_eq!(bank.ids().collect::<Vec<_>>(), [SoundId::new(5, 0)]);

    let sound = bank.sample(SoundId::new(5, 0)).expect("the bank has sound 5,0")?;
    assert_eq!(sound.channels, 1);
    assert_eq!(sound.sample_rate, 22050);
    assert_eq!(sound.samples, [100, -100]);

    assert!(bank.sample(SoundId::new(5, 1)).is_none());
    Ok(())
}

// Stands in for a real .snd file: a 512-byte header, then sound 5,0.
fn bank_with_one_sound() -> Vec<u8> {
    // A mono, 16-bit, 22050 Hz WAV file with the samples 100 and -100.
    let wave = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x22\x56\0\0\x44\xac\0\0\x02\0\x10\0\
        data\x04\0\0\0\x64\0\x9c\xff";
    let mut bytes = b"ElecbyteSnd\0\0\0\0\0".to_vec();
    // How many sounds there are, and where the first one starts.
    bytes.extend([1u32, 512].map(u32::to_le_bytes).concat());
    bytes.resize(512, 0);
    // Where the next sound starts (0 for none), the WAV's length, the group and the number.
    bytes.extend([0, wave.len() as u32, 5, 0].map(u32::to_le_bytes).concat());
    bytes.extend(wave);
    bytes
}
```

To open a real bank, replace `bank_with_one_sound()` with `std::fs::read("kfm.snd")?`. Then choose a sound from `ids`, which lists them in no particular order, and drop the checks on this example's values.

## Using it in a host

Parse each bank once, when its character or screen loads. Parsing finds the sounds without decoding them. Decode a sound when you load it or first play it, create your audio library's sound from the result, and keep that for later plays. With more than one channel, `samples` holds them interleaved. If your audio library reads WAV files itself, give it the bytes from `SoundFile::wave` instead.

`sample` returns `None` when the bank has no sound with that ID, and `Some(Err(_))` when it can't decode the sound's WAV. One bad sound doesn't stop you from using the others.

Music is not in the bank. A stage or screen names an ordinary audio file for it. `MusicDefinition` reads that file's path, volume and loop points from a text section parsed with [mugen-text](../mugen-text/). Your host opens and plays the file.

## Limits

- `SoundSample` decodes 8-bit and 16-bit PCM WAV. Other WAV data, such as 24-bit or floating point, returns `SoundError::UnsupportedWave`.
- If two sounds in a bank have the same ID, you get the first.
- A bank or WAV that is cut short can still open, with only the sounds or samples that are there.
- The crate reads `.snd` files and has no writer for them.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-sounds --open`. [Public exports](src/lib.rs)
- See which files name a sound bank, and the keys that set music and its loop. [Game audio](https://jefersondaniel.com/retro-mugen/reference/formats/audio/)
- See a host that decodes each sound on its first play, or find another part of the engine. [retro-mugen-engine-host audio](../retro-mugen-engine-host/src/audio.rs) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
