# ytm-gui

A lightweight native music player for Linux, written in Rust with [egui](https://github.com/emilk/egui).
Browse **YouTube Music** or your **Spotify** library in one app. No Electron, no browser tab: the UI is a
small native window and audio is played by a headless [`mpv`](https://mpv.io).

Spotify songs are played through their match on YouTube Music, so no Spotify Premium is needed.
ytm-gui also shares its login, queue and resume point with the `ytm` CLI
([ytm-player](https://github.com/peternaame-boop/ytm-player)), so you can switch between the terminal and the GUI.

## Features

**Library and browsing**

- **YouTube Music**: Home, Explore, your Library (playlists, songs, albums, artists, subscriptions) and Liked music
- **Spotify**: Home with your Daily Mixes and Made For You, Liked Songs, your playlists, albums and artists
  (pinned first, with filters and search), artist pages and search. Pick a service on first launch and switch
  any time in *Settings*
- **Search** with suggestions as you type, recent searches and filters
- **Playlists**: create, rename, delete, remove songs and drag to reorder (YouTube Music); remove and reorder
  songs in your own Spotify playlists
- **Like** and **save** on either service; **copy a Spotify playlist or album to YouTube Music**
- Long lists show the first songs right away and load the rest in the background

**Playback**

- `mpv` + `yt-dlp`, with stream URLs resolved ahead of time so skipping is instant
- **Music without the music video bits**: a music video plays as its official audio-only version when there is
  one, and intros, skits and sound-effect scenes marked on [SponsorBlock](https://sponsor.ajay.app) are cut out of
  the song, so the timer and lyrics run straight through
- **Crossfade** between songs, **queue** with radio, play next, add to queue, shuffle and repeat
- **Offline cache**: songs you play often are kept on disk and start instantly
- **Session sync** with the `ytm` CLI: queue, volume, shuffle, repeat and resume position

**Lyrics**

- A full-window view tinted with the artwork's colour (press `L`), swept word by word when the lyrics are
  word-timed
- Sources: [Spicy Lyrics](https://developers.spicylyrics.org) and Musixmatch (word-synced, need your own key /
  token), YouTube Music and [LRCLIB](https://lrclib.net) (synced), [Genius](https://genius.com) (plain).
  *Best available* asks them all and keeps the most precise answer

**Desktop**

- **MPRIS** media keys, optional song-change notifications (`notify-send`), **Discord Rich Presence** (optional)
- **Keyboard shortcuts**: press `?` in the app for the list
- Headers take their colour from the artwork; customisable accent colour and interface scale

## Requirements

- Linux (X11 or Wayland) with OpenGL
- [`mpv`](https://mpv.io) and [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) on your `PATH`
- A YouTube Music account (see [Login](#login)), also when browsing Spotify, since songs play from YouTube Music
- Optional: a Spotify account, free or Premium

## Install

### Prebuilt binary

Builds are published on the [Releases](../../releases) page: **Dev build** is the latest `dev` branch, tagged
releases are stable. With a copy of `install.sh`:

```sh
./install.sh --github          # latest dev build
./install.sh --github stable   # latest tagged release
```

Or download `ytm-gui-linux-x86_64.tar.gz` yourself and run `./install.sh ytm-gui-linux-x86_64.tar.gz`.
It installs to `~/.local/bin/ytm-gui` with a launcher entry and icon; `./install.sh --uninstall` removes it
(settings and cache are kept).

### From source

`rust-toolchain.toml` selects nightly automatically, and linking uses `clang` + `mold`:

```sh
cargo build --release
./install.sh
```

## Login

### YouTube Music

**Continue with Google (recommended).** Your browser opens google.com/device with a code already on your
clipboard. Paste it, approve, and you're in. Tokens are stored in `~/.config/ytm-gui/oauth.json` and refreshed
automatically.

This needs a Google OAuth client, set once in *Settings → Account*:

1. [Google Cloud Console](https://console.cloud.google.com/) → create a project → *APIs & Services* → enable
   **YouTube Data API v3**.
2. *OAuth consent screen*: External, add your Google account under **Test users**.
3. *Credentials* → *Create credentials* → *OAuth client ID* → type **TVs and Limited Input devices**.
4. Copy the client ID and secret into *Settings → Account*.

While the consent screen is in *Testing*, Google expires the sign-in after 7 days. Publishing the app (no
verification needed for personal use) removes that limit.

**Paste browser headers (fallback).** Under *Other ways to sign in*, paste the request headers (or a cURL command,
or the cookie) of a music.youtube.com `browse` request from your browser's devtools. It's checked with YouTube
Music and saved to `~/.config/ytm-player/auth.json`, the file the `ytm` CLI uses (previous copy kept as
`auth.json.bak`).

### Spotify

*Settings → Spotify → Connect* opens Spotify's sign-in page in your browser; after you approve, the app keeps the
login in `~/.config/ytm-gui/spotify.json`.

> **Spotify support is unofficial.** Spotify's public Web API no longer serves personal mixes, so ytm-gui reads
> your library the way Spotify's own web player does. This isn't allowed by Spotify's terms of use and can stop
> working whenever Spotify changes its web player. Use it at your own risk.

## Lyrics sources

*Settings → Lyrics → Source* picks one source or **Best available** (the default).

| Source | Timing | Needs |
| --- | --- | --- |
| Spicy Lyrics | word / line | Your own key: create an application at [developers.spicylyrics.org](https://developers.spicylyrics.org) and paste its secret key (`sl_sk_...`) in *Settings → Lyrics*. Community syncs are credited to their uploader and maker under the lyrics, as the API's terms require. |
| Musixmatch | word / line | The user token of your own signed-in Musixmatch session (the `usertoken` parameter its requests carry). Without one, Musixmatch answers with decoy lyrics for a different song, which the app detects and ignores. |
| YouTube Music | line | Nothing |
| LRCLIB | line, sometimes word | Nothing |
| Genius | none (plain) | Nothing; only used when no other source has lyrics |

Every answer is checked against the song's title and artist, so a source that finds a different song is ignored.

## Privacy

Besides YouTube Music (and Spotify, if connected), ytm-gui talks to:

- **SponsorBlock** (`sponsor.ajay.app`) with the video ID of each song, to find parts to cut. Turn off with
  *Settings → Skip intros*.
- The **lyrics sources** you enabled, with the song's title, artist and length.
- **Discord**, only if Rich Presence is enabled.

## Files

| Path | What |
| --- | --- |
| `~/.config/ytm-player/auth.json` | Browser-cookie login (shared with the CLI) |
| `~/.config/ytm-player/session.json` | Queue and resume point (shared with the CLI) |
| `~/.config/ytm-gui/settings.json` | Settings (incl. your OAuth client) |
| `~/.config/ytm-gui/oauth.json` | Google sign-in tokens |
| `~/.config/ytm-gui/spotify.json` | Spotify sign-in tokens |
| `~/.config/ytm-gui/spotify-matches.json` | Spotify song → YouTube Music match |
| `~/.config/ytm-gui/queue.json` | Queue with Spotify songs (the CLI's session can't hold them) |
| `~/.cache/ytm-gui/` | Offline cache and log (`ytm-gui.log`) |

## Troubleshooting

- **Self-test:** `ytm-gui --probe` loads Home, Explore, every Library tab and a search against your account and
  prints what it found. Paste its output when reporting a bug.
- **Log:** `~/.cache/ytm-gui/ytm-gui.log`. Spotify requests are logged as `spotify ...`.
- **No sound / songs don't start:** check that `mpv` and `yt-dlp` are installed and up to date (`yt-dlp -U`).
- **Spotify pages stop loading** with "Spotify changed its web player": the query IDs in `src/spotify.rs` need
  updating from the current web player. Please open an issue.

## Development

```sh
./dev.sh            # build + run (debug)
./dev.sh --probe    # API self-test
cargo test
```

Work happens on the `dev` branch; `main` holds released versions. See [ROADMAP.md](ROADMAP.md) for what's
planned. The code lives in `src/`: `app/` is the UI and app state (one file per concern, `app/views/` per
screen and panel), `innertube.rs` + `parse.rs` talk to YouTube Music, `spotify.rs` to Spotify, `player.rs`
drives `mpv`.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).

## Disclaimer

This is an unofficial client, not affiliated with, endorsed by, or connected to YouTube, Google or Spotify.
