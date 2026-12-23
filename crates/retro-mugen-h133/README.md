# retro-mugen-h133

`retro-mugen-h133` plays a M.U.G.E.N game on Linux devices with an Allwinner H133 chip, such as HDMI game sticks.
Use it to build the program you copy to one of these devices.

You supply the game, packed for retro-mugen, and a way to start a program on the device. The program takes the whole screen and reads the gamepads itself. It draws with the processor, so it needs no graphics chip and no window system.

If you only want to play, download the ready-made program instead. [Play on an H133 device](https://jefersondaniel.com/retro-mugen/play/#play-on-a-device-with-an-allwinner-h133)

## Run from the checkout

You build the program on a Linux computer, from the root of the repository. You need Rust from [rustup](https://rustup.rs/), an ARM linker and, to check the result, the QEMU emulator. On Debian or Ubuntu:

```sh
rustup target add thumbv7neon-unknown-linux-gnueabihf
sudo apt-get install gcc-arm-linux-gnueabihf libc6-dev-armhf-cross qemu-user
```

## First example

**1. Build the program.** The device's C library is too old to link with, so `+crt-static` puts one inside the program. The two `PROFILE` settings optimise the whole program as one unit, because the processor also draws the game.

```sh
CARGO_TARGET_THUMBV7NEON_UNKNOWN_LINUX_GNUEABIHF_LINKER=arm-linux-gnueabihf-gcc \
CARGO_TARGET_THUMBV7NEON_UNKNOWN_LINUX_GNUEABIHF_RUSTFLAGS="-C target-cpu=cortex-a7 -C target-feature=+crt-static" \
CARGO_PROFILE_RELEASE_LTO=fat \
CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
cargo build --locked --release --target thumbv7neon-unknown-linux-gnueabihf -p retro-mugen-h133
```

The result is one file, `target/thumbv7neon-unknown-linux-gnueabihf/release/retro-mugen-h133`.

**2. Check that it starts.** Your computer doesn't have the device's display driver, so the program must stop when it asks for it:

```sh
qemu-arm target/thumbv7neon-unknown-linux-gnueabihf/release/retro-mugen-h133 .
```

```text
Error: could not open /dev/disp, the Allwinner display driver
```

A warning about sound may come first. This check doesn't open a game.

**3. Run it on the device.** Pack your game with [retro-mugen-packer](../retro-mugen-packer/). Copy the program and the packed game to the device, then start the program there with the game's folder, the one that contains `data/`:

```sh
./retro-mugen-h133 /path/to/MyGame-packed
```

The game fills the screen and opens with its logo or title screen. Without a folder, the program uses the one you start it from. To quit, hold **Select** and **Start** for a second. How to add the program to the device's own menu depends on the device.

## Using it in a host

The code here is one call, `engine_sunxi::run::<retro_mugen::RetroMugen>()`. `RetroMugen` is the game from [retro-mugen](../retro-mugen/), and `engine_sunxi` is the library of [`rge-sunxi`](https://crates.io/crates/rge-sunxi), retro-game-engine's host for these devices. To run your own retro-game-engine game on them, use the `rge-sunxi` version that matches your `rge-engine`, and call `run` with the type that implements the engine's `Game` trait.

The host saves settings in `save/mugen-engine/` inside the game's folder, so that folder must be writable. It writes its log to standard error. These environment variables help when you test on a device:

| Variable | Effect |
|---|---|
| `ENGINE_SUNXI_STATS=300` | Prints frame timings every 300 frames. |
| `ENGINE_SUNXI_LOG_INPUT=1` | Prints gamepad events, to see what a gamepad sends. |
| `ENGINE_SUNXI_FRAMES=600` | Stops after 600 frames. |
| `ENGINE_SUNXI_THREADS=1` | Draws with one processor core instead of two. |

## Limits

- The device's Linux must provide Allwinner's display driver, `/dev/disp`, and its memory allocator, `/dev/ion`. Without either, the program stops with an error.
- Sound goes only to the first ALSA device, `/dev/snd/pcmC0D0p`, which is HDMI on the stick the host was written for. If it can't be opened, the game runs silent.
- There is no online play, keyboard or rumble.

## Further reading

- See the whole program, and the build that releases use. [src/main.rs](src/main.rs) · [`h133` job](../../.github/workflows/compile-programs.yml)
- Look up the gamepad buttons, or what each platform supports. [Controls](https://jefersondaniel.com/retro-mugen/play/controls/) · [Supported platforms](https://jefersondaniel.com/retro-mugen/play/compatibility/)
- Build for another platform, or find another part of the engine. [Build from source](../../README.md#build-from-source) · [Workspace crate map](../../README.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
