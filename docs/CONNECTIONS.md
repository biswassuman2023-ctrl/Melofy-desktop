# Account, Discord, Last.fm, listening together, Spotify

29 December 2026. What each connection does, what you set up once, and where it stops. All are off until you turn them on. Keys and sign-ins lie in the Credential Manager of Windows.

## Google account

Shows liked songs and your playlists under Playlists. Melofy only reads.

1. Open the [Google Cloud console](https://console.cloud.google.com/) and make a project.
2. Turn on **YouTube Data API v3** for it.
3. Fill in the consent screen. Publish it as "In production"; as "Testing", Google ends each sign-in after some days.
4. Make a client ID of the kind **Desktop app**.
5. In Melofy, open Settings, Account. Paste the client ID and the secret, save, and sign in in your browser.

**Limits:** Google does not give YouTube's history to any program, so Melofy keeps its own on this computer. It can be turned off and cleared. The sign-in is not used for playing songs.

## Discord

Shows title, artist and cover of the song in your Discord status.

1. Open the [Discord developer page](https://discord.com/developers/applications) and make an application with the name Melofy.
2. Copy its **Application ID** to Settings, Connections, and turn the switch on.

Discord must run on the same computer.

## Last.fm

Writes down what you hear: after half of a song or four minutes, never for songs under 30 seconds.

1. Make a key on [Last.fm](https://www.last.fm/api/account/create).
2. Paste the key and the shared secret in Settings, Connections, then press Connect and allow it in your browser.

Without internet, songs wait on this computer and are sent later.

## Listening together

One person starts a room and sends the invitation. The others join, and their player follows the host. Guests can add songs; these go to the queue of the host. Up to 16 people.

**Only the names, the songs and the position are passed on, never audio.** Each Melofy plays the song itself, so songs from your own files cannot be shared.

| Where | What you need |
|---|---|
| Same home network | Nothing. The host's Melofy is the meeting place, on port 47600. Windows may ask once whether Melofy may use the network |
| Internet | A small server that runs `melofy-relay` behind HTTPS. Its address goes into Settings, Together |

In the home network the connection is not encrypted. The room ends when the host leaves.

```powershell
.\dev.cmd build --release -p melofy-relay
```

## Playlists from Spotify

Reads files and never signs in to Spotify, whose interface for programs is only open to Premium members and five people for each program.

1. Ask for your account data on [Spotify's privacy page](https://www.spotify.com/account/privacy/). It comes by mail after some days. Tables from Exportify work as well.
2. Unpack it, then choose the folder in Settings, Connections.

Melofy looks for each song on YouTube Music by title, artist and length, one after another. You can stop and go on later. Songs that it is not sure about are listed, with a button to search for them. The playlists are saved on this computer.

## Tested and not tested

Finding songs is tested with a table of ten songs and the real YouTube Music, and Discord also over the real pipe of Windows with a stand-in. The rest is tested against pretend servers that answer as the documentation of each service says. **Not tested:** real accounts at Google, Discord and Last.fm, a real file from Spotify, and two real computers in one room.
