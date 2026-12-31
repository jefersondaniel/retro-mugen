---
title: Publish a game as a web page or an Android app
description: Put a M.U.G.E.N game on a web page that runs retro-mugen in the browser, or make an Android app that contains the game.
---

If you make games, you can give players a web page or an Android app that contains your game. To play a
game yourself, you don't need this page: [download retro-mugen](../../play/).

These two aren't in the downloads, so you build them from retro-mugen's source code:

1. [Install Rust and get the source](https://github.com/jefersondaniel/retro-mugen/blob/main/CONTRIBUTING.md#build-from-source).
2. [Pack your game](../../play/pack/).

Then follow [Make a web page](#make-a-web-page) or [Make an Android app](#make-an-android-app).

## Make a web page

These commands are for a Linux or macOS terminal in the folder of the source, and they need Python 3.

1. Install the web target for Rust:

   ```sh
   rustup target add wasm32-unknown-unknown
   ```

2. Install the `wasm-bindgen` tool in the version that retro-mugen uses. To find the version, open
   `Cargo.lock`, look for `name = "wasm-bindgen"` and read the next line. Write that number in place
   of `X.Y.Z`:

   ```sh
   cargo install wasm-bindgen-cli --version X.Y.Z --locked
   ```

3. Build the page:

   ```sh
   crates/retro-mugen/web/build.sh
   ```

4. Link the packed game into the page's folder, with the name `content`:

   ```sh
   ln -s ~/games/MyGame-packed crates/retro-mugen/web/content
   ```

5. Start a local web server:

   ```sh
   python3 crates/retro-mugen/web/serve.py --port 3000
   ```

6. Open `http://localhost:3000/` in your browser.

### If a fight doesn't start in the browser

The browser must support Web Workers. While a fight loads, the workers work out what each
character's moves can do for the computer players. Without them, the menus open, but the fight
doesn't start. The browser's console says why.

If you publish the game, copy the whole `crates/retro-mugen/web` folder and put the packed game in
its `content` folder. Include everything in `pkg/`, especially `pkg/snippets/`. The workers load
files from there too. If your site uses a content security policy, make sure it allows module
workers.

### Serve the game files

Use a server that answers HTTP `Range` requests. These let the browser ask for part of a file. The
character select screen reads portraits from the select cache when it can. Otherwise, it requests
just the parts of the sprite files that contain the portraits. When a fight loads, the browser
requests each fighter's whole sprite file in one request.

- The included `serve.py` answers `Range` requests and returns `304 Not Modified` when the browser
  already has an up-to-date copy.
- `python3 -m http.server` ignores `Range`. Without a select cache, the first portrait of each
  character then costs a download of the whole sprite file.
- nginx, Apache, Caddy and many static web hosts support `Range` by default.
- Turn off compression on the fly for `.sff` and `.snd` files. The browser needs to request byte
  ranges from the original files.

File paths are case-sensitive. You don't need retro-game-engine's `asset-index.txt`, because
retro-mugen never asks the server to list a folder.

## Make an Android app

To make an app, you need the source code, the Android SDK and NDK, and a JDK. The script
`scripts/package-android-app.sh` takes a packed game and writes an APK. Its first lines list what to
install. Run it in the folder of the source:

```sh
scripts/package-android-app.sh ~/games/MyGame-packed MyGame.apk \
  --app-id com.example.mygame --label "My Game"
```

Choose a different `--app-id` for each game. Android treats two apps with the same id as one, so the
second would replace the first.
