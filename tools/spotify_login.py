#!/usr/bin/env python3
"""Connects the Kindle display to your Spotify account. Needed once, and again after 180 days.

Plug in the Kindle first. You log in on Spotify's own page in your browser; this script never sees your
password. It saves the login only on the Kindle (weather-display/spotify), because Spotify may replace it
at any time, which would make a second copy useless. Keep that file private.

    python3 tools/spotify_login.py <client id>

The client id comes from your app on https://developer.spotify.com/dashboard, with the redirect URI
http://127.0.0.1:8888/callback. It is only needed the first time.
"""
import base64, hashlib, http.server, json, os, secrets, sys, threading, time, urllib.error, urllib.parse, urllib.request, webbrowser
from pathlib import Path

ACCOUNTS = os.environ.get("SPOTIFY_ACCOUNTS", "https://accounts.spotify.com")
KINDLE = Path(os.environ.get("KINDLE_FOLDER", "/Volumes/Kindle/weather-display"))
FILE = KINDLE / "spotify"
BACK = "http://127.0.0.1:8888/callback"
SCOPES = "user-read-playback-state user-modify-playback-state"


def old_client():
    lines = FILE.read_text().splitlines() if FILE.exists() else []
    return next((l[7:] for l in lines if l.startswith("client=")), "")


def ask(client):
    """Opens Spotify's login page and waits until it sends the browser back here."""
    verifier, state, answer = secrets.token_urlsafe(64), secrets.token_urlsafe(16), {}
    challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).rstrip(b"=").decode()

    class Back(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            url = urllib.parse.urlparse(self.path)
            got = {k: v[0] for k, v in urllib.parse.parse_qs(url.query).items()}
            fine = url.path == "/callback" and got.get("state") == state
            if fine:
                answer.update(got)
            self.send_response(200 if fine else 404)
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.end_headers()
            self.wfile.write(b"Done. You can close this tab and go back to the Terminal." if fine else b"Not found")

        def log_message(self, *_):
            pass

    try:
        server = http.server.HTTPServer(("127.0.0.1", 8888), Back)
    except OSError:
        sys.exit("Another program uses port 8888. Close it and try again.")
    server.timeout = 5
    url = ACCOUNTS + "/authorize?" + urllib.parse.urlencode({
        "client_id": client, "response_type": "code", "redirect_uri": BACK, "state": state,
        "scope": SCOPES, "code_challenge_method": "S256", "code_challenge": challenge})
    print("Your browser opens Spotify's login page. If not, open this address yourself:\n" + url, flush=True)
    threading.Thread(target=webbrowser.open, args=(url,), daemon=True).start()
    end = time.time() + 300
    while not answer and time.time() < end:
        server.handle_request()
    server.server_close()
    if "code" not in answer:
        sys.exit(f"No login: {answer.get('error', 'nothing came back within 5 minutes')}")
    return answer["code"], verifier


def fetch_login(client, code, verifier):
    form = urllib.parse.urlencode({"grant_type": "authorization_code", "code": code, "redirect_uri": BACK,
                                   "client_id": client, "code_verifier": verifier}).encode()
    try:
        import ssl
        # Python from python.org has no certificates of its own; macOS brings a list.
        context = ssl.create_default_context(cafile="/etc/ssl/cert.pem" if Path("/etc/ssl/cert.pem").exists() else None)
        with urllib.request.urlopen(ACCOUNTS + "/api/token", form, timeout=20, context=context if ACCOUNTS.startswith("https") else None) as r:
            return json.load(r)["refresh_token"]
    except urllib.error.HTTPError as e:
        sys.exit(f"Spotify refused the login (status {e.code}). Is the client id right?")


def save(path, content):
    new = path.with_name(path.name + ".new")
    with open(os.open(new, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w") as f:
        f.write(content)
        f.flush()
        os.fsync(f.fileno())
    os.replace(new, path)


def main():
    if not KINDLE.is_dir():
        sys.exit(f"The Kindle is not plugged in, or the display is not installed ({KINDLE}).")
    client = sys.argv[1] if len(sys.argv) > 1 else old_client()
    if len(client) != 32 or not client.isalnum():
        sys.exit(__doc__)
    refresh = fetch_login(client, *ask(client))
    content = f"client={client}\nrefresh={refresh}\nsince={int(time.time() // 86400)}\n"
    save(FILE, content)
    print("Login saved, valid until " + time.strftime("%d.%m.%Y", time.localtime(time.time() + 180 * 86400)) + ".")
    print("Eject the Kindle, then start the display again.")


if __name__ == "__main__":
    main()
