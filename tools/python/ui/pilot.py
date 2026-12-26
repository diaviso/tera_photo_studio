"""Pilote la vraie application, comme un utilisateur : clics, clavier, boîtes de Windows.

Protocole WebDriver officiel (msedgedriver) pour la page, messages Windows pour les
boîtes de fichiers et la taille de la fenêtre. Pillow pour les captures de la fenêtre.
"""

import base64
import contextlib
import ctypes
import json
import os
import socket
import subprocess
import time
import urllib.error
import urllib.request
from ctypes import wintypes
from pathlib import Path

from PIL import Image

USER32 = ctypes.WinDLL("user32", use_last_error=True)
# Sans cela, Windows donne des tailles fausses dès que l'écran est agrandi (125 %, 150 %…).
USER32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
KERNEL32 = ctypes.WinDLL("kernel32", use_last_error=True)
GDI32 = ctypes.WinDLL("gdi32", use_last_error=True)
for made in (USER32.GetDC, GDI32.CreateCompatibleDC, GDI32.CreateCompatibleBitmap, GDI32.SelectObject):
    made.restype = ctypes.c_void_p
CALLBACK = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
USER32.SendMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPVOID]
USER32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
USER32.GetDlgItem.restype = wintypes.HWND
USER32.GetDlgItem.argtypes = [wintypes.HWND, ctypes.c_int]
USER32.EnumWindows.argtypes = [CALLBACK, wintypes.LPARAM]
USER32.EnumChildWindows.argtypes = [wintypes.HWND, CALLBACK, wintypes.LPARAM]
SYNCHRONIZE = 0x100000
WM_SETTEXT, WM_CLOSE, BM_CLICK = 0x000C, 0x0010, 0x00F5
PW_RENDERFULLCONTENT = 2
WM_KEYDOWN, WM_KEYUP, VK_RETURN = 0x0100, 0x0101, 0x0D
FILE_NAME, FOLDER_NAME, OK, CANCEL = 0x047C, 0x0480, 1, 2
KEYS = {
    "enter": "\ue007",
    "escape": "\ue00c",
    "left": "\ue012",
    "up": "\ue013",
    "right": "\ue014",
    "down": "\ue015",
    "tab": "\ue004",
    "delete": "\ue017",
    "end": "\ue010",
    "home": "\ue011",
    "pageup": "\ue00e",
    "pagedown": "\ue00f",
}
BUSY = ":disabled, [aria-disabled=true]"
MODIFIERS = {"ctrl": "\ue009", "shift": "\ue008"}


class GuiThread(ctypes.Structure):
    """Ce que Windows dit d'une fenêtre : où va le clavier (GUITHREADINFO)."""

    _fields_ = (
        ("cbSize", wintypes.DWORD),
        ("flags", wintypes.DWORD),
        ("active", wintypes.HWND),
        ("focus", wintypes.HWND),
        ("capture", wintypes.HWND),
        ("menu", wintypes.HWND),
        ("moving", wintypes.HWND),
        ("caret", wintypes.HWND),
        ("caret_place", wintypes.RECT),
    )


def wait(what, condition, seconds=30.0, every=0.1):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        found = condition()
        if found:
            return found
        time.sleep(every)
    raise AssertionError(f"délai dépassé ({seconds} s) : {what}")


def window_text(handle, function=USER32.GetWindowTextW):
    text = ctypes.create_unicode_buffer(512)
    function(handle, text, 512)
    return text.value


def windows(pid=None, name=None, title=None):
    """Fenêtres visibles d'un processus, d'une classe ou d'un titre."""
    found = []

    def visit(handle, _):
        owner = wintypes.DWORD()
        USER32.GetWindowThreadProcessId(wintypes.HWND(handle), ctypes.byref(owner))
        if (
            USER32.IsWindowVisible(wintypes.HWND(handle))
            and (pid is None or owner.value == pid)
            and (name is None or window_text(handle, USER32.GetClassNameW) == name)
            and (title is None or window_text(handle) == title)
        ):
            found.append((handle, owner.value))
        return True

    USER32.EnumWindows(CALLBACK(visit), 0)
    return found


def children(parent, name):
    found = []

    def visit(handle, _):
        if window_text(handle, USER32.GetClassNameW) == name:
            found.append(handle)
        return True

    USER32.EnumChildWindows(parent, CALLBACK(visit), 0)
    return found


def parent_of(pid):
    """Processus qui a lancé celui-ci."""
    facts = (ctypes.c_size_t * 6)()  # PROCESS_BASIC_INFORMATION ; le parent est le dernier champ
    handle = KERNEL32.OpenProcess(0x1000, False, pid)
    ctypes.WinDLL("ntdll").NtQueryInformationProcess(handle, 0, ctypes.byref(facts), ctypes.sizeof(facts), None)
    KERNEL32.CloseHandle(handle)
    return facts[5]


class App:
    """Une ouverture de l'application, sur un dossier de données à part."""

    def __init__(self, program, driver, data, scale=None, intro=False):
        self.program, self.data = Path(program).resolve(), Path(data).resolve()
        with socket.create_server(("127.0.0.1", 0)) as free:  # plusieurs essais peuvent tourner ensemble
            self.port = free.getsockname()[1]
        env = dict(os.environ)
        if scale:
            env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--force-device-scale-factor={scale}"
        quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
        self.driver = subprocess.Popen([str(Path(driver).resolve()), f"--port={self.port}"], env=env, **quiet)
        self.session = ""
        try:
            wait("pilote", self._ready, 10)
            options = {"binary": str(self.program), "args": [f"--data-dir={self.data}"]}
            wanted = {"alwaysMatch": {"browserName": "webview2", "ms:edgeOptions": options, "timeouts": {"script": 50000}}}
            started = time.monotonic()
            self.session = "/session/" + self.ask("POST", "/session", {"capabilities": wanted})["sessionId"]
            wait("écran", lambda: self.exists(".rail, [data-id=intro]"))
            self.started_in = round(time.monotonic() - started, 2)
            if not intro and self.exists("[data-id=intro]"):
                self.click("[data-id=intro-skip]")
                wait("bibliothèque", lambda: self.exists(".rail"))
            # Notre fenêtre, et pas celle d'un autre essai ou de l'utilisateur.
            ours = [w for w in windows(title="TeraPhoto Studio") if parent_of(w[1]) == self.driver.pid]
            self.window, self.pid = ours[0]
        except BaseException:
            self.driver.kill()
            raise

    def __enter__(self):
        return self

    def __exit__(self, failure, *_):
        if failure and self.running():
            with contextlib.suppress(AssertionError, OSError):  # la vraie erreur passe d'abord
                self.screenshot(self.data.parent / f"echec-{self.data.name}.png")
        self.close()

    def _ready(self):
        try:
            return self.ask("GET", "/status", timeout=1)["ready"]
        except OSError:
            return False

    def ask(self, method, path, body=None, timeout=60):
        data = None if body is None else json.dumps(body).encode()
        request = urllib.request.Request(
            f"http://127.0.0.1:{self.port}{path}", method=method, data=data, headers={"Content-Type": "application/json"}
        )
        try:
            with urllib.request.urlopen(request, timeout=timeout) as reply:  # noqa: S310
                return json.load(reply)["value"]
        except urllib.error.HTTPError as error:
            raise AssertionError(json.loads(error.read())["value"]["message"][:400]) from None

    def js(self, script, *arguments):
        return self.ask("POST", self.session + "/execute/sync", {"script": script, "args": list(arguments)})

    def find(self, css):
        return next(iter(self.ask("POST", self.session + "/element", {"using": "css selector", "value": css}).values()))

    def exists(self, css):
        return self.js("return !!document.querySelector(arguments[0])", css)

    def text(self, css):
        return self.js("return document.querySelector(arguments[0])?.textContent ?? null", css)

    def click(self, css):
        """Vrai clic de souris : échoue si l'élément est absent, grisé ou caché par un autre."""
        script = f"const e = document.querySelector(arguments[0]); return !!e && !e.matches('{BUSY}')"
        wait(f"{css} utilisable", lambda: self.js(script, css))
        until = time.monotonic() + 5
        while True:
            try:
                return self.ask("POST", f"{self.session}/element/{self.find(css)}/click", {})
            except AssertionError as error:
                # Pendant une transition d'écran, c'est la page entière qui reçoit le clic.
                if "would receive the click: <html" not in str(error) or time.monotonic() > until:
                    raise
                time.sleep(0.1)

    def click_text(self, css, text):
        script = "return [...document.querySelectorAll(arguments[0])]"
        script += f".findIndex(e => e.textContent.trim() === arguments[1] && !e.matches('{BUSY}'))"
        index = wait(f"{css} « {text} »", lambda: self.js(script, css, text) + 1) - 1
        found = self.ask("POST", self.session + "/elements", {"using": "css selector", "value": css})
        self.ask("POST", f"{self.session}/element/{next(iter(found[index].values()))}/click", {})

    def point(self, *steps):
        """Gestes de la souris : ("pointerMove", css ou (x, y)), ("pointerDown",), ("pointerUp",)."""
        actions = []
        for kind, *where in steps:
            step = {"type": kind}
            if kind == "pointerMove":
                target = where[0]
                if isinstance(target, str):
                    script = "const r = document.querySelector(arguments[0]).getBoundingClientRect();"
                    target = self.js(script + "return [r.x + r.width / 2, r.y + r.height / 2]", target)
                step |= {"x": round(target[0]), "y": round(target[1]), "duration": 60, "origin": "viewport"}
            else:
                step["button"] = 0
            actions.append(step)
        source = {"type": "pointer", "id": "souris", "parameters": {"pointerType": "mouse"}, "actions": actions}
        self.ask("POST", self.session + "/actions", {"actions": [source]})

    def drag(self, source, target):
        """Glisse un élément sur un autre, qui peut n'apparaître qu'une fois le geste commencé."""
        self.point(("pointerMove", source), ("pointerDown",))
        x, y = self.js("const r = document.querySelector(arguments[0]).getBoundingClientRect(); return [r.x + 40, r.y + 40]", source)
        self.point(("pointerMove", (x, y)))
        wait(f"cible {target}", lambda: self.exists(target), 3)
        self.point(("pointerMove", target))
        self.point(("pointerMove", target), ("pointerUp",))

    def type(self, css, text):
        self.click(css)
        self.press("a", "ctrl")
        self.ask("POST", f"{self.session}/element/{self.find(css)}/value", {"text": text})

    def press(self, key, *modifiers):
        held = [MODIFIERS[m] for m in modifiers]
        key = KEYS.get(key, key)
        steps = [{"type": "keyDown", "value": k} for k in [*held, key]]
        steps += [{"type": "keyUp", "value": k} for k in [key, *reversed(held)]]
        self.ask("POST", self.session + "/actions", {"actions": [{"type": "key", "id": "clavier", "actions": steps}]})

    def screenshot(self, file):
        Path(file).write_bytes(base64.b64decode(self.ask("GET", self.session + "/screenshot")))

    def resize(self, width, height):
        """Taille utile de la page, en pixels de la page."""
        for _ in range(3):
            inner = self.js("return [innerWidth, innerHeight, devicePixelRatio]")
            rect = wintypes.RECT()
            USER32.GetWindowRect(self.window, ctypes.byref(rect))
            w = rect.right - rect.left + round((width - inner[0]) * inner[2])
            h = rect.bottom - rect.top + round((height - inner[1]) * inner[2])
            USER32.SetWindowPos(self.window, None, 0, 0, w, h, 0x0014)
            time.sleep(0.4)
        return self.js("return [innerWidth, innerHeight, devicePixelRatio]")

    def dialog(self):
        """Boîte de fichiers ou de question ouverte par l'application."""
        return wait("boîte de Windows", lambda: windows(self.pid, "#32770"))[0][0]

    def choose(self, *paths, folder=False):
        """Remplit la boîte de fichiers de Windows et valide."""
        box = self.dialog()
        control = FOLDER_NAME if folder else FILE_NAME
        field = wait("champ du nom", lambda: USER32.GetDlgItem(box, control))
        edits = children(field, "Edit")
        text = str(paths[0]) if len(paths) == 1 else " ".join(f'"{p}"' for p in paths)
        time.sleep(0.4)
        USER32.SendMessageW(edits[0] if edits else field, WM_SETTEXT, 0, ctypes.c_wchar_p(text))
        USER32.PostMessageW(USER32.GetDlgItem(box, OK), BM_CLICK, 0, 0)
        wait("fermeture de la boîte", lambda: not USER32.IsWindow(wintypes.HWND(box)), 15)

    def answer(self, label):
        """Répond à une question de Windows par le texte du bouton."""
        box = self.dialog()
        buttons = {window_text(b).replace("&", ""): b for b in children(box, "Button")}
        USER32.PostMessageW(buttons[label], BM_CLICK, 0, 0)

    def nobody(self):
        """Dit « il n'y a personne » ; si l'application croit voir quelqu'un, le confirme aussi dans Windows."""
        self.click('[data-id="nobody"]')
        wait("réponse", lambda: windows(self.pid, "#32770") or not self.exists('[data-id="nobody"]'), 10)
        if windows(self.pid, "#32770"):
            self.answer("Il n'y a personne")
        wait("protection levée", lambda: not self.exists('[data-id="nobody"]'), 10)

    def accept_default(self):
        """Appuie sur Entrée dans une question de Windows : le bouton proposé d'office répond."""
        box = self.dialog()
        thread = USER32.GetWindowThreadProcessId(wintypes.HWND(box), None)
        info = GuiThread(cbSize=ctypes.sizeof(GuiThread))

        def focused():
            USER32.GetGUIThreadInfo(thread, ctypes.byref(info))
            return info.focus

        button = wait("bouton prêt", focused, 5)
        USER32.PostMessageW(wintypes.HWND(button), WM_KEYDOWN, VK_RETURN, 0)
        USER32.PostMessageW(wintypes.HWND(button), WM_KEYUP, VK_RETURN, 0)
        wait("fermeture de la question", lambda: not USER32.IsWindow(wintypes.HWND(box)), 10)

    def display_programs(self):
        """Programmes d'affichage (« renderer ») nés de cette ouverture, et d'elle seule."""
        script = "Get-CimInstance Win32_Process |"
        script += ' ForEach-Object { "$($_.ProcessId)|$($_.ParentProcessId)|$($_.CommandLine)" }'
        command = ["powershell", "-NoProfile", "-Command", script]
        listed = subprocess.run(command, capture_output=True, text=True, errors="replace", timeout=20, check=True).stdout
        rows = [line.split("|", 2) for line in listed.splitlines() if line.count("|") >= 2]
        parents = {int(pid): int(parent) for pid, parent, _ in rows if pid.isdigit() and parent.isdigit()}
        renderers = {int(pid) for pid, _, line in rows if pid.isdigit() and "--type=renderer" in line}

        def ours(pid):
            seen = set()
            while pid in parents and pid not in seen and pid != self.pid:
                seen.add(pid)
                pid = parents[pid]
            return pid == self.pid

        return {pid for pid in renderers if ours(pid)}

    def stop(self, pids):
        for pid in pids:
            handle = KERNEL32.OpenProcess(1, False, pid)
            KERNEL32.TerminateProcess(handle, 1)
            KERNEL32.CloseHandle(handle)

    def picture(self, file):
        """Dessin de cette fenêtre et d'elle seule, sans passer par la page.

        Jamais une photo de l'écran : une autre fenêtre de l'utilisateur peut être devant.
        """
        rect = wintypes.RECT()
        USER32.GetWindowRect(self.window, ctypes.byref(rect))
        width, height = rect.right - rect.left, rect.bottom - rect.top
        screen = ctypes.c_void_p(USER32.GetDC(None))
        paper = ctypes.c_void_p(GDI32.CreateCompatibleDC(screen))
        drawing = ctypes.c_void_p(GDI32.CreateCompatibleBitmap(screen, width, height))
        GDI32.SelectObject(paper, drawing)
        USER32.PrintWindow(wintypes.HWND(self.window), paper, PW_RENDERFULLCONTENT)
        header = (ctypes.c_uint32 * 10)(40, width, 2**32 - height, 1 | 32 << 16)
        pixels = ctypes.create_string_buffer(width * height * 4)
        lines = GDI32.GetDIBits(paper, drawing, 0, height, pixels, header, 0)
        GDI32.DeleteDC(paper)
        GDI32.DeleteObject(drawing)
        USER32.ReleaseDC(None, screen)
        assert lines == height, "fenêtre impossible à dessiner"
        Image.frombuffer("RGB", (width, height), pixels, "raw", "BGRX", 0, 1).save(file)

    def ask_to_close(self):
        USER32.PostMessageW(self.window, WM_CLOSE, 0, 0)

    def running(self):
        """Le programme lui-même, et pas seulement sa fenêtre."""
        handle = KERNEL32.OpenProcess(SYNCHRONIZE, False, self.pid)
        if not handle:
            return False
        alive = KERNEL32.WaitForSingleObject(handle, 0) != 0
        KERNEL32.CloseHandle(handle)
        return alive

    def close_every_window(self):
        """Windows demande à toutes les fenêtres du programme de se fermer, la vraie en dernier."""
        for handle, _ in windows(self.pid):
            if handle != self.window:
                USER32.PostMessageW(handle, WM_CLOSE, 0, 0)
        time.sleep(1)
        self.ask_to_close()

    def kill(self):
        """Coupure brutale : aucun code de fermeture ne s'exécute."""
        handle = KERNEL32.OpenProcess(1, False, self.pid)
        KERNEL32.TerminateProcess(handle, 1)
        KERNEL32.CloseHandle(handle)
        self.driver.kill()

    def close(self):
        if self.running():
            self.ask_to_close()
            time.sleep(0.5)
            if windows(self.pid, "#32770"):
                self.kill()
            wait("sortie complète du programme", lambda: not self.running(), 15)
        self.driver.kill()
