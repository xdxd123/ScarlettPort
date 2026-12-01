# Bringing your PS5 save over

You can continue a save from the PS5 version of the game in ScarlettPort. Both consoles write the same save file; only the wrapping around it differs, and the launcher makes that wrapping for you.

This is for your own saves from your own console. It needs a PS5 on which you can run an FTP server while the game is running, which in practice means a console with custom firmware. A stock console only gives you encrypted save images (PS Plus cloud, or the `sdimg_` files), and those cannot be read by anyone but the console.

Tested once so far: one save at 11% from game version 01.002.001 on firmware 13.60, loaded in ScarlettPort on 2026-11-29.

## What you need

- The PS5 and the PC on the same network.
- An FTP server running on the PS5 that stays up while the game runs. Note its port (often 2121 or 1337).
- The PS5's IP address: Settings, Network, Connection Status, View Connection Status.
- Python 3 on the PC, for the copy script.
- ScarlettPort set up and started at least once, so it has made its own save folder.

## Step 1: back up the encrypted save (optional, recommended)

With any FTP client, copy this folder from the console to the PC:

```
/user/home/<user id>/savedata_prospero/<title id>/
```

It holds files named `sdimg_SAVEDATA...`. They are encrypted and cannot be imported. Keep them only as a safety copy.

## Step 2: copy the readable save

The game opens a save for under a second each time you save or load. The script asks for the file continuously, so it has a copy when that moment comes.

1. Start the game on the PS5 and load into the world.
2. If the FTP server stopped when the game started, turn it on again.
3. On the PC, from the ScarlettPort folder:

   ```
   python scripts/ps5-save-grab.py <PS5 IP> --port 2121 --out ps5-save
   ```

4. In the game, within the next ten minutes:
   - Open Game, Load Game and load the save you want.
   - Once in the world, open Game, Save Game and save it to the same slot.
   - Do both two or three times.
5. The script prints a line for each save it gets, with the save's name:

   ```
   21:04:07  got SARC0001 (309024 bytes): Gear Up -> ps5-save/SARC0001-210407-09e10752
   ```

`SARC0000` is slot 1, `SARC0001` is slot 2, and so on. `SARC0015` is the autosave. If a slot was caught more than once, use the newest file.

If nothing is caught, the FTP server is probably not reachable while the game runs. Check that you can still list `/mnt/sandbox/` with an FTP client during play.

## Step 3: import it

1. Open the ScarlettPort launcher and go to **Saves**.
2. Click **Import PS5 save** and pick the file from step 2.
3. The launcher says which slot it used, for example `Imported "Gear Up" into slot 2`.
4. In the game, open Game, Load Game. The save is listed with its own name, percentage and date. The game can already be running; it reads the list each time the menu opens.
5. After it loads, save once in the game. From then on it is an ordinary ScarlettPort save.

The import never overwrites a save: it takes the first free manual slot. Your saves are also backed up before each Play, as always.

## If it does not work

| What you see | What it means |
|---|---|
| "this is not a readable save file" | You picked an `sdimg_` image or another file. Use a file from step 2. |
| "this is the game's settings or profile file" | Pick a file named `SARC` and four digits. |
| "no saves yet" | Start the game in ScarlettPort once and let it reach the first autosave. |
| The slot is listed but "Couldn't load" | The file was caught while the game was writing it. Catch it again during a load instead of a save. |
| The slot is not listed | Report it with the game versions on both sides. |

Loading a save from the middle of the game puts you straight into the open world, which is much heavier than the opening. Expect a low frame rate for the first minutes while shaders for that area are built.

## How it works

The save file starts with `ASAV`, a 0x170-byte header (name, time, sizes, slot), then the packed save. That file is identical in layout on both consoles.

The Xbox version stores it in a container with two blobs:

- `Save Game Data`: the file itself.
- `Save Game Header`: 296 bytes that repeat the file's size, time, sizes and name, and carry two check values.

The check values are Jenkins one-at-a-time hashes with bytes taken as signed:

- bytes 8 to 11: the hash of the whole `Save Game Data` blob.
- bytes 12 to 15: the hash of the header's own fields, chained in this order: time (0x10, 8 bytes), name (0x24, 256 bytes), 0x18, 0x1c, 0x20 (4 bytes each), then the first hash (8, 4 bytes).

The game lists a slot only when the second value is right, and loads it only when the first one matches the data. The import writes the slot's name and number into the file, builds the header, and stores both as a new container in the runtime's save folder. The code is in `launcher/src/ps5save.rs`.
