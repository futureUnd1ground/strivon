"""A short, uncombined Meta press toggles the launcher in the active session."""
import ctypes
import os
import selectors
import subprocess
import sys
import time

from evdev import InputDevice, ecodes, list_devices

META = {ecodes.KEY_LEFTMETA, ecodes.KEY_RIGHTMETA}
WHEELS = {ecodes.REL_WHEEL, ecodes.REL_HWHEEL, ecodes.REL_WHEEL_HI_RES, ecodes.REL_HWHEEL_HI_RES}
binary = sys.argv[1]
selector = selectors.DefaultSelector()
devices = {}
down = None
launcher = None


def session_allows_launcher():
    session = os.environ.get("XDG_SESSION_ID")
    if not session:
        session = subprocess.run(
            ["loginctl", "show-user", str(os.getuid()), "--property=Display", "--value"],
            capture_output=True, text=True, check=False,
        ).stdout.strip()
    if not session:
        return False
    state = subprocess.run(
        ["loginctl", "show-session", session, "--property=Active", "--property=LockedHint"],
        capture_output=True, text=True, check=False,
    ).stdout.splitlines()
    if "Active=yes" not in state or "LockedHint=no" not in state:
        return False
    for locker in ("swaylock", "hyprlock", "waylock"):
        if subprocess.run(["pgrep", "-u", str(os.getuid()), "-x", locker],
                          stdout=subprocess.DEVNULL, check=False).returncode == 0:
            return False
    return True


def toggle_launcher():
    global launcher
    layers = subprocess.run(["niri", "msg", "layers"], capture_output=True, text=True, check=False)
    if layers.returncode != 0:
        return
    if '"strivon-launcher"' in layers.stdout:
        cache = os.environ.get("XDG_CACHE_HOME") or os.path.expanduser("~/.cache")
        subprocess.run(
            ["quickshell", "ipc", "--path", os.path.join(cache, "strivon", "shell.qml"),
             "call", "strivon-picker", "cancel"],
            stdout=subprocess.DEVNULL, check=False,
        )
    elif launcher is None or launcher.poll() is not None:
        launcher = subprocess.Popen([binary, "overlay"])


def remove(path):
    item = devices.pop(path, None)
    if item is not None:
        selector.unregister(item)
        item.close()


def refresh():
    present = set(list_devices())
    for path in set(devices) - present:
        remove(path)
    for path in present - set(devices):
        try:
            item = InputDevice(path)
            keys = set(item.capabilities().get(ecodes.EV_KEY, ()))
        except OSError:
            continue
        if not (keys & META or ecodes.BTN_LEFT in keys):
            item.close()
            continue
        devices[path] = item
        selector.register(item, selectors.EVENT_READ)


def watch_devices():
    """Subscribe to creation and removal of evdev nodes."""
    libc = ctypes.CDLL(None, use_errno=True)
    fd = libc.inotify_init1(os.O_CLOEXEC | os.O_NONBLOCK)
    if fd < 0:
        return None
    mask = 0x100 | 0x200 | 0x4 | 0x40 | 0x80
    if libc.inotify_add_watch(fd, b"/dev/input", mask) < 0:
        os.close(fd)
        return None
    selector.register(fd, selectors.EVENT_READ, "hotplug")
    return fd


if __name__ == "__main__":
    hotplug = watch_devices()
    refresh()
    while True:
        ready = selector.select(None if hotplug is not None else 3)
        if not ready:
            refresh()
        for key, _ in ready:
            if key.data == "hotplug":
                try:
                    os.read(hotplug, 65536)
                except BlockingIOError:
                    pass
                refresh()
                continue
            item = key.fileobj
            try:
                events = tuple(item.read())
            except BlockingIOError:
                continue
            except OSError:
                if down and down[0] == item.path:
                    down = None
                remove(item.path)
                continue
            for event in events:
                if event.type == ecodes.EV_KEY and event.code in META:
                    if event.value == 1:
                        if down is None:
                            held = False
                            for source in list(devices.values()):
                                try:
                                    held |= bool(set(source.active_keys()) - META)
                                except OSError:
                                    pass
                            down = (item.path, event.code, time.monotonic(), held)
                        else:
                            down = (down[0], down[1], down[2], True)
                    elif event.value == 0 and down and (item.path, event.code) == down[:2]:
                        _, _, start, combined = down
                        down = None
                        if not combined and time.monotonic() - start <= 0.4 and session_allows_launcher():
                            toggle_launcher()
                elif down and ((event.type == ecodes.EV_KEY and event.value == 1)
                               or (event.type == ecodes.EV_REL and event.code in WHEELS)):
                    down = (down[0], down[1], down[2], True)
