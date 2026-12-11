#!/usr/bin/env python3
"""USB camera stream on loopback. No ML models or inference."""
import argparse, base64, collections, json, logging, math, os, socket, subprocess, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit, parse_qs
import gi

gi.require_version("Gst", "1.0")
from gi.repository import Gst

Gst.init(None)
WEB = os.path.join(os.path.dirname(__file__), "web", "index.html")
CAMERA = os.environ.get("TINKER_CAMERA", "/dev/video0")


class Camera:
    def __init__(self):
        self.lock = threading.Condition()
        self.viewers = 0
        self.active_until = 0
        self.frame = None
        self.frame_at = 0
        self.sequence = 0
        self.recent = collections.deque(maxlen=32)
        self.state = {"camera": "idle", "fps": 0, "error": None}
        threading.Thread(target=self.run, daemon=True).start()

    def touch(self):
        with self.lock:
            now = time.monotonic()
            self.active_until = now + 4
            self.lock.notify_all()
            return (
                (self.frame, self.frame_at)
                if self.state["camera"] == "live" and 0 <= now - self.frame_at < 1
                else (None, 0)
            )

    def add_viewer(self):
        with self.lock:
            self.viewers += 1
            self.lock.notify_all()

    def remove_viewer(self):
        with self.lock:
            self.viewers = max(0, self.viewers - 1)
            self.lock.notify_all()

    def status(self):
        with self.lock:
            return dict(
                self.state,
                viewers=self.viewers
                + (1 if time.monotonic() < self.active_until else 0),
            )

    def next_frame(self, last):
        with self.lock:
            self.lock.wait_for(lambda: self.sequence != last, timeout=3)
            return self.sequence, self.frame

    def run(self):
        while True:
            with self.lock:
                self.lock.wait_for(
                    lambda: self.viewers > 0 or time.monotonic() < self.active_until
                )
                self.state.update(camera="connecting", error=None)
            pipeline = None
            try:
                if not os.path.exists(CAMERA):
                    raise RuntimeError("USB camera not found")
                subprocess.run(
                    ["v4l2-ctl", "-d", CAMERA, "--set-ctrl=exposure_auto_priority=0"],
                    check=True,
                    timeout=3,
                    stdout=subprocess.DEVNULL,
                )
                pipeline = Gst.parse_launch(
                    'v4l2src device="'
                    + CAMERA
                    + '" ! image/jpeg,width=640,height=480,framerate=30/1 ! appsink name=sink max-buffers=1 drop=true sync=false'
                )
                sink = pipeline.get_by_name("sink")
                pipeline.set_state(Gst.State.PLAYING)
                last = time.monotonic()
                fps = 0.0
                while True:
                    with self.lock:
                        if not self.viewers and time.monotonic() >= self.active_until:
                            break
                    sample = sink.emit("try-pull-sample", 8 * Gst.SECOND)
                    if sample is None:
                        raise RuntimeError("Camera did not provide frames")
                    buf = sample.get_buffer()
                    ok, mapping = buf.map(Gst.MapFlags.READ)
                    if not ok:
                        raise RuntimeError("Cannot map camera frame")
                    try:
                        jpeg = bytes(mapping.data)
                    finally:
                        buf.unmap(mapping)
                    if not jpeg.startswith(b"\xff\xd8"):
                        raise RuntimeError("Camera frame is not JPEG")
                    now = time.monotonic()
                    instant = 1 / max(now - last, 0.001)
                    fps = instant if not fps else fps * 0.8 + instant * 0.2
                    last = now
                    with self.lock:
                        self.frame = jpeg
                        self.frame_at = now
                        self.recent.append((now, jpeg))
                        self.sequence += 1
                        self.state.update(camera="live", fps=round(fps, 1), error=None)
                        self.lock.notify_all()
                    del sample, buf, mapping, jpeg
            except Exception as e:
                logging.exception("Camera error")
                with self.lock:
                    self.state.update(camera="error", fps=0, error=str(e))
                time.sleep(3)
            finally:
                if pipeline is not None:
                    pipeline.set_state(Gst.State.NULL)
                with self.lock:
                    if not self.viewers and time.monotonic() >= self.active_until:
                        self.frame = None
                        self.state.update(camera="idle", fps=0, error=None)


class HandsBuffer:
    def __init__(self):
        self.lock = threading.Lock()
        self.demand_until = 0
        self.capture_at = 0
        self.sequence = 0
        self.hands = []
        self.elapsed_ms = None

    def request(self):
        with self.lock:
            now = time.monotonic()
            self.demand_until = now + 5
            fresh = 0 <= now - self.capture_at < 1.5
            return {
                "captured_at": self.capture_at if fresh else None,
                "sequence": self.sequence,
                "hands": self.hands if fresh else [],
                "fresh": fresh,
                "elapsed_ms": self.elapsed_ms if fresh else None,
                "age_ms": round((now - self.capture_at) * 1000) if fresh else None,
            }

    def demand(self):
        with self.lock:
            return time.monotonic() < self.demand_until

    def publish(self, data):
        captured = float(data["captured_at"])
        elapsed = float(data["elapsed_ms"])
        hands = data["hands"]
        now = time.monotonic()
        if (
            not math.isfinite(captured)
            or not math.isfinite(elapsed)
            or not 0 <= now - captured < 3
            or not 0 <= elapsed < 3000
            or not isinstance(hands, list)
            or len(hands) > 2
        ):
            raise ValueError("invalid data")
        for h in hands:
            if (
                h["side"] not in ("left", "right")
                or not isinstance(h["landmarks"], list)
                or len(h["landmarks"]) != 21
            ):
                raise ValueError("invalid hand")
            if not all(
                math.isfinite(float(h[k])) for k in ("x", "y", "pinch", "confidence")
            ):
                raise ValueError("invalid hand values")
            if not all(
                isinstance(p, list)
                and len(p) == 2
                and all(math.isfinite(float(c)) for c in p)
                for p in h["landmarks"]
            ):
                raise ValueError("invalid landmarks")
        with self.lock:
            if captured <= self.capture_at:
                raise ValueError("out of order")
            self.capture_at = captured
            self.elapsed_ms = elapsed
            self.hands = hands
            self.sequence += 1


SETTINGS_PATH = os.path.join(
    os.path.dirname(__file__), "..", "state", "controller.json"
)
DEFAULT_SETTINGS = {
    "left": 0.1,
    "top": 0.1,
    "right": 0.9,
    "bottom": 0.9,
    "smoothing": 0.25,
    "mirror": True,
    "drag_delay_ms": 700,
    "pinch_on": 0.75,
    "pinch_off": 0.45,
    "timeout_ms": 500,
}


def validate_settings(data):
    if not isinstance(data, dict):
        raise ValueError("invalid settings fields")
    data = dict(data)
    if "timeout_ms" not in data:
        data["timeout_ms"] = 500
    if set(data) == set(DEFAULT_SETTINGS) - {"pinch_on", "pinch_off"}:
        data.update(pinch_on=0.75, pinch_off=0.45)
    if set(data) != set(DEFAULT_SETTINGS):
        raise ValueError("invalid settings fields")
    out = {}
    for key in ("left", "top", "right", "bottom", "smoothing", "pinch_on", "pinch_off"):
        value = data[key]
        if (
            isinstance(value, bool)
            or not isinstance(value, (int, float))
            or not math.isfinite(value)
        ):
            raise ValueError("invalid setting")
        out[key] = float(value)
    if (
        not all(0 <= out[k] <= 1 for k in ("left", "top", "right", "bottom"))
        or out["right"] - out["left"] < 0.15
        or out["bottom"] - out["top"] < 0.15
        or not 0.05 <= out["smoothing"] <= 1
        or not 0 <= out["pinch_off"] < out["pinch_on"] <= 1
        or out["pinch_on"] - out["pinch_off"] < 0.099999
    ):
        raise ValueError("invalid settings range")
    if (
        not isinstance(data["mirror"], bool)
        or type(data["drag_delay_ms"]) is not int
        or not 150 <= data["drag_delay_ms"] <= 2000
    ):
        raise ValueError("invalid settings")
    if type(data["timeout_ms"]) is not int or not 200 <= data["timeout_ms"] <= 2000:
        raise ValueError("invalid timeout")
    out["timeout_ms"] = data["timeout_ms"]
    out["mirror"] = data["mirror"]
    out["drag_delay_ms"] = data["drag_delay_ms"]
    return out


class ControlBuffer:
    def __init__(self):
        self.lock = threading.Lock()
        self.requested = False
        self.generation = 0
        self.owner = None
        self.lease = 0
        self.client_at = 0
        self.client_state = "disconnected"
        self.client_generation = 0
        self.leading = "left"
        self.settings = dict(DEFAULT_SETTINGS)
        try:
            with open(SETTINGS_PATH) as f:
                self.settings = validate_settings(json.load(f))
        except FileNotFoundError:
            pass
        except (OSError, ValueError, TypeError):
            logging.warning("Ignoring invalid saved cursor settings")

    def expire(self, now):
        if self.requested and (now >= self.lease or now - self.client_at > 3):
            self.requested = False
            self.owner = None
            self.generation += 1

    def client_heartbeat(self):
        with self.lock:
            self.client_at = time.monotonic()

    def acknowledge(self, generation, state):
        if (
            state not in ("disabled", "enabled", "dry-run", "lost", "error")
            or not isinstance(generation, int)
            or generation < 0
        ):
            raise ValueError("invalid client status")
        with self.lock:
            self.client_at = time.monotonic()
            self.client_state = state
            self.client_generation = generation
            if (
                state in ("disabled", "lost", "error")
                and self.requested
                and generation == self.generation
            ):
                self.requested = False
                self.owner = None
                self.generation += 1

    def snapshot(self):
        with self.lock:
            now = time.monotonic()
            self.expire(now)
            connected = now - self.client_at < 3
            return {
                "requested": self.requested,
                "generation": self.generation,
                "leading": self.leading,
                "client_connected": connected,
                "client_state": self.client_state if connected else "disconnected",
                "client_generation": self.client_generation,
                "settings": dict(self.settings),
            }

    def action(self, data):
        action = data.get("action")
        owner = data.get("owner", "")
        if (
            not isinstance(owner, str)
            or len(owner) != 32
            or any(c not in "0123456789abcdef" for c in owner)
        ):
            raise ValueError("invalid owner")
        with self.lock:
            now = time.monotonic()
            self.expire(now)
            if action == "arm":
                if now - self.client_at >= 3:
                    raise RuntimeError("client offline")
                if self.requested and self.owner != owner:
                    raise RuntimeError("another session owns control")
                if not self.requested:
                    self.generation += 1
                self.requested = True
                self.owner = owner
                self.lease = now + 4
            elif action == "heartbeat":
                if not self.requested or self.owner != owner:
                    raise RuntimeError("control not armed")
                self.lease = now + 4
            elif action == "disarm":
                if self.requested:
                    self.generation += 1
                self.requested = False
                self.owner = None
            elif action == "settings":
                if self.requested:
                    raise RuntimeError("disable control before settings")
                settings = validate_settings(data.get("settings"))
                os.makedirs(os.path.dirname(SETTINGS_PATH), exist_ok=True)
                temp = SETTINGS_PATH + ".tmp"
                with open(temp, "w") as f:
                    json.dump(settings, f)
                    f.flush()
                    os.fsync(f.fileno())
                os.replace(temp, SETTINGS_PATH)
                self.settings = settings
                self.owner = None
                self.generation += 1
            elif action == "side":
                side = data.get("leading")
                if side not in ("left", "right"):
                    raise ValueError("invalid hand")
                self.leading = side
                self.requested = False
                self.owner = None
                self.generation += 1
            else:
                raise ValueError("invalid action")


class Handler(BaseHTTPRequestHandler):
    server_version = "TinkerCamera/1.0"

    def send_data(self, status, payload, content_type):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(payload)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(payload)

    def respond(self, status, data):
        self.send_data(
            status,
            json.dumps(data, ensure_ascii=False).encode("utf8"),
            "application/json; charset=utf-8",
        )

    def setup(self):
        super().setup()
        self.connection.settimeout(15)
        self.connection.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)

    def do_GET(self):
        path = self.path.split("?", 1)[0]
        if path == "/health":
            return self.respond(200, {"status": "ok", "service": "camera-only"})
        if path == "/api/status":
            return self.respond(200, self.server.camera.status())
        if path == "/api/hands":
            if parse_qs(urlsplit(self.path).query).get("client") == ["1"]:
                self.server.control.client_heartbeat()
            data = self.server.hands.request()
            data["control"] = self.server.control.snapshot()
            query = parse_qs(urlsplit(self.path).query)
            unchanged = query.get("after_sequence") == [str(data["sequence"])]
            if data["fresh"] and query.get("image") == ["1"] and not unchanged:
                with self.server.camera.lock:
                    jpeg = next(
                        (
                            jpeg
                            for stamp, jpeg in self.server.camera.recent
                            if stamp == data["captured_at"]
                        ),
                        None,
                    )
                if jpeg is not None:
                    data["frame_jpeg"] = base64.b64encode(jpeg).decode("ascii")
            return self.respond(200, data)
        if path == "/api/controller":
            self.server.control.client_heartbeat()
            return self.respond(200, self.server.control.snapshot())
        if path == "/internal/hands-demand":
            return self.respond(200, {"requested": self.server.hands.demand()})
        if path == "/frame.jpg":
            frame, captured_at = self.server.camera.touch()
            after = parse_qs(urlsplit(self.path).query).get("after")
            if after:
                try:
                    threshold = float(after[0])
                except (ValueError, TypeError):
                    return self.respond(400, {"error": "invalid timestamp"})
                if not math.isfinite(threshold) or threshold > time.monotonic() + 0.1:
                    return self.respond(400, {"error": "invalid timestamp"})
                with self.server.camera.lock:
                    self.server.camera.lock.wait_for(
                        lambda: self.server.camera.frame_at > threshold, timeout=0.2
                    )
                frame, captured_at = self.server.camera.touch()
            exact = parse_qs(urlsplit(self.path).query).get("at")
            if exact:
                if after:
                    return self.respond(400, {"error": "conflicting timestamps"})
                try:
                    target = float(exact[0])
                except (ValueError, TypeError):
                    return self.respond(400, {"error": "invalid timestamp"})
                if not math.isfinite(target):
                    return self.respond(400, {"error": "invalid timestamp"})
                with self.server.camera.lock:
                    match = next(
                        (
                            (stamp, jpeg)
                            for stamp, jpeg in self.server.camera.recent
                            if abs(stamp - target) < 0.000001
                        ),
                        None,
                    )
                if match is None:
                    return self.respond(404, {"error": "frame expired"})
                captured_at, frame = match
            if frame is None:
                return self.respond(503, {"error": "waiting for fresh camera frame"})
            self.send_response(200)
            self.send_header("Content-Type", "image/jpeg")
            self.send_header("Content-Length", str(len(frame)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Captured-Monotonic", str(captured_at))
            self.end_headers()
            self.wfile.write(frame)
            return
        if path == "/":
            with open(WEB, "rb") as f:
                return self.send_data(200, f.read(), "text/html; charset=utf-8")
        if path == "/stream.mjpg":
            self.send_response(200)
            self.send_header(
                "Content-Type", "multipart/x-mixed-replace; boundary=frame"
            )
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            cam = self.server.camera
            cam.add_viewer()
            last = -1
            try:
                while True:
                    seq, frame = cam.next_frame(last)
                    if seq == last or frame is None:
                        self.wfile.write(b"\r\n")
                        self.wfile.flush()
                        continue
                    last = seq
                    self.wfile.write(
                        b"--frame\r\nContent-Type: image/jpeg\r\nContent-Length: "
                        + str(len(frame)).encode()
                        + b"\r\n\r\n"
                        + frame
                        + b"\r\n"
                    )
                    self.wfile.flush()
            except (
                BrokenPipeError,
                ConnectionResetError,
                ConnectionAbortedError,
                TimeoutError,
                OSError,
            ):
                pass
            finally:
                cam.remove_viewer()
            return
        self.respond(404, {"error": "not found"})

    def do_POST(self):
        if self.path not in (
            "/internal/hands",
            "/internal/client-state",
            "/api/control",
        ):
            return self.respond(404, {"error": "not found"})
        if self.path == "/api/control":
            if (
                self.headers.get("Origin")
                not in ("http://127.0.0.1:8765", "http://localhost:8765")
                or self.headers.get("Content-Type", "").split(";")[0]
                != "application/json"
            ):
                return self.respond(403, {"error": "invalid origin"})
        try:
            n = int(self.headers.get("Content-Length", "-1"))
            if not 2 <= n <= 16384:
                return self.respond(400, {"error": "invalid length"})
            data = json.loads(self.rfile.read(n).decode("utf8"))
            if self.path == "/internal/hands":
                self.server.hands.publish(data)
            elif self.path == "/internal/client-state":
                self.server.control.acknowledge(data["generation"], data["state"])
            else:
                self.server.control.action(data)
            return self.respond(
                200, {"status": "ok", "control": self.server.control.snapshot()}
            )
        except RuntimeError as e:
            return self.respond(409, {"error": str(e)})
        except OSError:
            logging.exception("Cannot persist cursor settings")
            return self.respond(500, {"error": "cannot save settings"})
        except (ValueError, KeyError, TypeError, UnicodeDecodeError, OverflowError):
            return self.respond(400, {"error": "invalid request"})

    def log_message(self, fmt, *args):
        if not self.path.startswith(
            (
                "/api/status",
                "/frame.jpg",
                "/api/hands",
                "/api/controller",
                "/internal/hands",
            )
        ):
            super().log_message(fmt, *args)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--port", type=int, default=8765)
    a = p.parse_args()
    logging.basicConfig(level=logging.INFO)
    server = ThreadingHTTPServer(("127.0.0.1", a.port), Handler)
    server.daemon_threads = True
    server.camera = Camera()
    server.hands = HandsBuffer()
    server.control = ControlBuffer()
    logging.info("Camera-only service ready on 127.0.0.1:%d", a.port)
    server.serve_forever()


if __name__ == "__main__":
    main()
