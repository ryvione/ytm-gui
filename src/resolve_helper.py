import json
import sys
import threading

import yt_dlp

out_lock = threading.Lock()

def emit(obj):
    with out_lock:
        sys.stdout.write(json.dumps(obj) + "\n")
        sys.stdout.flush()

class Log:
    last = ""

    def debug(self, msg):
        pass

    info = warning = debug

    def error(self, msg):
        self.last = msg

FAST = {"youtube": {"player_client": ["visionos"]}}

def extract(vid, cookies, log, extractor_args=None):
    opts = {"format": "bestaudio/best", "noplaylist": True, "quiet": True, "no_warnings": True, "logger": log}
    if cookies:
        opts["cookiefile"] = cookies
    if extractor_args:
        opts["extractor_args"] = extractor_args
    with yt_dlp.YoutubeDL(opts) as ydl:
        return ydl.extract_info("https://music.youtube.com/watch?v=" + vid, download=False).get("url")

def resolve(vid, cookies):
    log = Log()
    try:
        url = None
        try:
            url = extract(vid, cookies, log, FAST)
        except Exception:
            pass
        url = url or extract(vid, cookies, log)
        emit({"id": vid, "url": url} if url else {"id": vid, "error": "no single-file format"})
    except BaseException as e:
        emit({"id": vid, "error": (log.last or str(e))[-300:]})

emit({"ready": True})
for line in sys.stdin:
    try:
        req = json.loads(line)
        vid, cookies = req["id"], req.get("cookies")
    except (ValueError, KeyError, TypeError):
        continue
    threading.Thread(target=resolve, args=(vid, cookies), daemon=True).start()
