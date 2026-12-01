#!/usr/bin/env python3
"""Copies your own save out of the PS5 version of the game in readable form.

The console keeps saves as encrypted images. While the game is running it opens one for under a
second each time you save or load, and for that moment the save is an ordinary file. This script
keeps asking the console's FTP server for that file, so it gets a copy when the moment comes.

It needs a console you can reach over FTP while the game runs. It reads; it changes nothing on
the console. See docs/PS5_SAVE_IMPORT.md.

    python ps5-save-grab.py 192.168.1.50 --port 2121 --out ps5-save

Then, in the game: load the save you want, save it again, and repeat two or three times.
"""
import argparse
import ftplib
import hashlib
import io
import os
import threading
import time

SLOTS = ["SARC%04d" % i for i in range(16)]  # 0-14 manual, 15 the autosave


def connect(host, port):
    f = ftplib.FTP()
    f.connect(host, port, timeout=10)
    f.login()
    f.voidcmd("TYPE I")
    return f


def names(f, path):
    lines = []
    f.retrlines("LIST " + path, lines.append)
    return [line.split(None, 8)[-1] for line in lines]


def find_game(host, port, title):
    """The game's folder under /mnt/sandbox: the one asked for, or the only PPSA title running."""
    f = connect(host, port)
    running = [n for n in names(f, "/mnt/sandbox") if n.startswith("PPSA") and n.endswith("_000")]
    f.quit()
    if title:
        running = [n for n in running if n.startswith(title)]
    if len(running) != 1:
        raise SystemExit("Start the game first (found %d running titles: %s). Use --title PPSAxxxxx to pick one."
                         % (len(running), ", ".join(running) or "none"))
    return "/mnt/sandbox/" + running[0]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("host", help="the console's IP address")
    ap.add_argument("--port", type=int, default=2121, help="its FTP port (default 2121)")
    ap.add_argument("--title", default="", help="the game's title id, if several games are open")
    ap.add_argument("--out", default="ps5-save", help="folder for the copies")
    ap.add_argument("--minutes", type=float, default=10, help="how long to keep trying")
    a = ap.parse_args()

    box = find_game(a.host, a.port, a.title)
    os.makedirs(a.out, exist_ok=True)
    end = time.time() + a.minutes * 60
    lock = threading.Lock()
    seen = set()

    def fetch(slot):
        f = connect(a.host, a.port)
        while time.time() < end:
            try:
                buf = io.BytesIO()
                f.retrbinary("RETR %s/savedata0/%s" % (box, slot), buf.write)
                data = buf.getvalue()
                # A whole save: it starts with ASAV and is as long as its header says (at 0x168).
                if len(data) < 0x170 or data[:4] != b"ASAV":
                    continue
                if int.from_bytes(data[0x168:0x16c], "little") != len(data):
                    continue  # caught while the game was still writing it
                digest = hashlib.sha1(data).hexdigest()[:8]
                with lock:
                    if (slot, digest) in seen:
                        continue
                    seen.add((slot, digest))
                    path = os.path.join(a.out, "%s-%s-%s" % (slot, time.strftime("%H%M%S"), digest))
                    with open(path, "wb") as o:
                        o.write(data)
                    title = data[0x28:0x128].decode("utf-16-le", "replace").split("\0")[0]
                    print("%s  got %s (%d bytes): %s -> %s" % (time.strftime("%H:%M:%S"), slot, len(data), title, path), flush=True)
            except ftplib.error_perm:
                pass  # not open right now
            except Exception:
                try:
                    f = connect(a.host, a.port)
                except Exception:
                    time.sleep(0.5)

    print("Watching %s for %g minutes. In the game: load your save, save it again, repeat." % (box, a.minutes), flush=True)
    for slot in SLOTS:
        threading.Thread(target=fetch, args=(slot,), daemon=True).start()
    while time.time() < end:
        time.sleep(1)
    print("Done: %d file(s) in %s. The newest copy of a slot is the one to import." % (len(seen), a.out))


if __name__ == "__main__":
    main()
