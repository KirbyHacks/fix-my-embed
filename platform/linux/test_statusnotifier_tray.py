#!/usr/bin/env python3
"""End-to-end ISS-13 regression test for the StatusNotifier tray.

Starts Xvfb, a private session bus, dbus-monitor, a mock
org.kde.StatusNotifierWatcher reporting IsStatusNotifierHostRegistered=true,
and the app under test. After the app registers, the watcher asynchronously
calls com.canonical.dbusmenu.GetLayout(0, -1) on /MenuBar, checks the reply
shape, exercises GetLayout/Properties.GetAll/icon/tooltip paths, verifies the
app is still alive, and asks the menu Quit item to exit cleanly.

Usage:
  python3 platform/linux/test_statusnotifier_tray.py --app /path/to/fix-my-embed
"""
import argparse
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import dbus
import dbus.mainloop.glib
from gi.repository import Gio, GLib

WATCHER_NAME = "org.kde.StatusNotifierWatcher"
WATCHER_PATH = "/StatusNotifierWatcher"
WATCHER_IFACE = "org.kde.StatusNotifierWatcher"
SNI_IFACE = "org.kde.StatusNotifierItem"
MENU_IFACE = "com.canonical.dbusmenu"
PROPS_IFACE = "org.freedesktop.DBus.Properties"

WATCHER_XML = """<node>
<interface name='org.kde.StatusNotifierWatcher'>
  <method name='RegisterStatusNotifierItem'>
    <arg type='s' name='service' direction='in'/>
  </method>
  <method name='RegisterStatusNotifierHost'>
    <arg type='s' name='service' direction='in'/>
  </method>
  <property name='IsStatusNotifierHostRegistered' type='b' access='read'/>
  <property name='ProtocolVersion' type='i' access='read'/>
  <property name='RegisteredStatusNotifierItems' type='as' access='read'/>
  <signal name='StatusNotifierItemRegistered'><arg type='s'/></signal>
  <signal name='StatusNotifierItemUnregistered'><arg type='s'/></signal>
  <signal name='StatusNotifierHostRegistered'/>
</interface>
</node>"""

EXPECTED_SNI_PROPS = {
    "AttentionIconName", "AttentionIconPixmap", "Category", "IconName", "IconPixmap",
    "Id", "ItemIsMenu", "Menu", "OverlayIconName", "OverlayIconPixmap", "Status",
    "Title", "ToolTip", "WindowId",
}


def plain(value):
    if isinstance(value, dbus.Boolean):
        return bool(value)
    if isinstance(value, (dbus.String, str)):
        return str(value)
    if isinstance(value, (dbus.Int32, dbus.UInt32, dbus.Int16, dbus.UInt16, dbus.Int64, dbus.UInt64, int)):
        return int(value)
    if isinstance(value, (dbus.Array, list)):
        return [plain(v) for v in value]
    if isinstance(value, (dbus.Dictionary, dict)):
        return {str(k): plain(v) for k, v in value.items()}
    if isinstance(value, (dbus.Struct, tuple)):
        return tuple(plain(v) for v in value)
    if isinstance(value, (bytes, bytearray)):
        return bytes(value)
    return value


def check_layout(layout, expect_id, expect_label, expect_children):
    if not isinstance(layout, (dbus.Struct, tuple)) or len(layout) != 3:
        return False, "layout is not a 3-tuple"
    item_id, props, children = layout
    item_id = plain(item_id)
    if item_id != expect_id:
        return False, "item id %r != %r" % (item_id, expect_id)
    props = plain(props)
    if props != expect_label:
        return False, "props %r != %r" % (props, expect_label)
    if not isinstance(children, (dbus.Array, list)):
        return False, "children is not an array"
    if children is None or len(children) != expect_children:
        return False, "children count %r != %r" % (len(children), expect_children)
    if expect_children:
        ids = [plain(child[0]) for child in children]
        labels = [plain(child[1]).get("label") for child in children]
        if ids != [1, 2]:
            return False, "child ids %r != [1, 2]" % (ids,)
        if labels != ["Open fix my embed", "Quit"]:
            return False, "child labels %r" % (labels,)
        for child in children:
            ok, reason = check_layout(child, plain(child[0]), plain(child[1]), 0)
            if not ok:
                return False, "child %r: %s" % (plain(child[0]), reason)
    return True, "id=%d props=%r children=%d" % (item_id, props, expect_children)


class TrayTest:
    def __init__(self, app, timeout, outdir):
        self.app = app
        self.timeout = timeout
        self.outdir = Path(outdir)
        self.outdir.mkdir(parents=True, exist_ok=True)
        self.procs = {}
        self.loop = GLib.MainLoop()
        self.failures = []
        self.checks = []
        self.result = {"app": app, "outdir": str(self.outdir)}
        self.done = False
        self.quitting = False
        self.app_proc = None
        self.app_sender = None
        self.query_dest = None
        self.registered_service = None
        self.expected = {
            "watcher_property": False,
            "layout_reply": False,
            "sni_getall": False,
            "sni_icon": False,
            "sni_tooltip": False,
            "menu_getall": False,
        }
        self.received = dict(self.expected)
        self.errors = {}
        self.stderr = b""

    def check(self, name, condition, detail=""):
        self.checks.append({"name": name, "ok": bool(condition), "detail": detail})
        print(("ok - " if condition else "not ok - ") + name + ((": " + detail) if detail else ""), flush=True)
        if not condition:
            self.failures.append(name + ((": " + detail) if detail else ""))

    # --- process setup -------------------------------------------------
    def start_daemon(self):
        p = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--print-address=1"],
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.procs["dbus-daemon"] = p
        addr = p.stdout.readline().strip()
        if not addr:
            raise RuntimeError("dbus-daemon did not print address: " + p.stderr.read())
        self.bus_addr = addr
        os.environ["DBUS_SESSION_BUS_ADDRESS"] = addr
        self.result["bus"] = addr

    def start_xvfb(self):
        use_tcp = False
        unix_dir = Path("/tmp/.X11-unix")
        try:
            if unix_dir.exists():
                probe = unix_dir / (".fme-x11-probe-%d" % os.getpid())
                probe.touch()
                probe.unlink()
            else:
                unix_dir.mkdir(mode=0o1777, exist_ok=True)
        except OSError:
            use_tcp = True
        number = None
        for n in range(90, 150):
            if use_tcp:
                with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
                    if s.connect_ex(("127.0.0.1", 6000 + n)) != 0:
                        number = n
                        break
            elif (not Path(f"/tmp/.X{n}-lock").exists() and
                  not Path(f"/tmp/.X11-unix/X{n}").exists()):
                number = n
                break
        if number is None:
            raise RuntimeError("no free X display for Xvfb")
        cmd = ["Xvfb", f":{number}", "-screen", "0", "1280x800x24"]
        if use_tcp:
            cmd += ["-nolisten", "local", "-listen", "tcp"]
        else:
            cmd += ["-nolisten", "tcp"]
        self.procs["xvfb"] = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        ready = False
        for _ in range(100):
            if use_tcp:
                with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
                    ready = s.connect_ex(("127.0.0.1", 6000 + number)) == 0
            else:
                ready = Path(f"/tmp/.X11-unix/X{number}").exists()
            if ready:
                break
            time.sleep(0.05)
        if not ready:
            raise RuntimeError("Xvfb did not start on display :%d" % number)
        display = f"127.0.0.1:{number}" if use_tcp else f":{number}"
        self.display = display
        os.environ["DISPLAY"] = display
        os.environ.pop("WAYLAND_DISPLAY", None)
        self.result["display"] = display

    def start_monitor(self):
        self.monitor_path = self.outdir / "dbus-monitor.log"
        self.monitor_file = open(self.monitor_path, "wb")
        self.procs["dbus-monitor"] = subprocess.Popen(
            ["dbus-monitor", "--address", self.bus_addr],
            stdout=self.monitor_file, stderr=subprocess.STDOUT)

    def start_watcher(self):
        dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
        self.dbus_bus = dbus.bus.BusConnection(self.bus_addr)
        self.dbus_bus.set_exit_on_disconnect(False)

        self.gio_conn = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.watcher_iface = Gio.DBusNodeInfo.new_for_xml(WATCHER_XML).interfaces[0]
        self.gio_conn.register_object(
            WATCHER_PATH, self.watcher_iface, self.on_watcher_call, self.on_watcher_property, None)
        reply = self.gio_conn.call_sync(
            "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "RequestName",
            GLib.Variant("(su)", (WATCHER_NAME, 0)), GLib.VariantType("(u)"),
            Gio.DBusCallFlags.NONE, 1000, None)
        request_reply = reply.unpack()[0]
        if request_reply != 1:
            raise RuntimeError("could not own %s: RequestName=%r" % (WATCHER_NAME, request_reply))
        self.props = dbus.Interface(
            self.dbus_bus.get_object(WATCHER_NAME, WATCHER_PATH, introspect=False), PROPS_IFACE)

    def on_watcher_property(self, connection, sender, object_path, interface_name, property_name):
        if property_name == "IsStatusNotifierHostRegistered":
            return GLib.Variant("b", True)
        if property_name == "ProtocolVersion":
            return GLib.Variant("i", 0)
        if property_name == "RegisteredStatusNotifierItems":
            return GLib.Variant("as", [self.registered_service] if self.registered_service else [])
        raise RuntimeError("unknown watcher property " + property_name)

    def on_watcher_call(self, connection, sender, object_path, interface_name, method_name, params, invocation):
        if method_name == "RegisterStatusNotifierItem":
            (service,) = params.unpack()
            self.app_sender = sender
            self.registered_service = service
            self.query_dest = service
            self.result["registration"] = {"sender": sender, "service": service}
            invocation.return_value(None)
            self.check("watcher accepts RegisterStatusNotifierItem",
                       service.startswith("org.kde.StatusNotifierItem-") and service.endswith("-1"),
                       "service=%s sender=%s" % (service, sender))
            if not self.quitting:
                # Asynchronous query, outside the Register handler callback.
                GLib.timeout_add(150, self.start_queries)
            return
        if method_name == "RegisterStatusNotifierHost":
            invocation.return_value(None)
            return
        invocation.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", method_name)

    def start_app(self):
        env = os.environ.copy()
        runtime = self.outdir / "run"
        runtime.mkdir(parents=True, exist_ok=True)
        os.chmod(runtime, 0o700)
        env["XDG_RUNTIME_DIR"] = str(runtime)
        env["FME_NO_UPDATE"] = "1"
        self.app_stdout_path = self.outdir / "app.stdout"
        self.app_stderr_path = self.outdir / "app.stderr"
        self.app_stdout = open(self.app_stdout_path, "wb")
        self.app_stderr = open(self.app_stderr_path, "wb")
        self.app_proc = subprocess.Popen([self.app], env=env,
                                         stdout=self.app_stdout, stderr=self.app_stderr)
        self.result["app_pid"] = self.app_proc.pid
        GLib.child_watch_add(self.app_proc.pid, self.on_app_exit)

    # --- D-Bus queries -------------------------------------------------
    def start_queries(self):
        if self.done:
            return False
        self.query_dest = self.registered_service
        self.props.Get(WATCHER_IFACE, "IsStatusNotifierHostRegistered",
                       reply_handler=self.on_watcher_property_reply,
                       error_handler=lambda e: self.query_error("watcher_property", e), timeout=10.0)
        self.send_get_layout()
        try:
            sns = dbus.Interface(
                self.dbus_bus.get_object(self.query_dest, "/StatusNotifierItem", introspect=False),
                PROPS_IFACE)
            menu_props = dbus.Interface(
                self.dbus_bus.get_object(self.query_dest, "/MenuBar", introspect=False),
                PROPS_IFACE)
            sns.GetAll(SNI_IFACE, reply_handler=self.on_sni_getall,
                       error_handler=lambda e: self.query_error("sni_getall", e), timeout=10.0)
            sns.Get(SNI_IFACE, "IconPixmap", reply_handler=self.on_sni_icon,
                    error_handler=lambda e: self.query_error("sni_icon", e), timeout=10.0)
            sns.Get(SNI_IFACE, "ToolTip", reply_handler=self.on_sni_tooltip,
                    error_handler=lambda e: self.query_error("sni_tooltip", e), timeout=10.0)
            menu_props.GetAll(MENU_IFACE, reply_handler=self.on_menu_getall,
                              error_handler=lambda e: self.query_error("menu_getall", e), timeout=10.0)
        except Exception as e:
            self.query_error("setup", e)
        return False

    def send_get_layout(self):
        msg = dbus.lowlevel.MethodCallMessage(self.query_dest, "/MenuBar", MENU_IFACE, "GetLayout")
        msg.append(dbus.Int32(0), dbus.Int32(-1), signature="ii")
        self.dbus_bus.send_message_with_reply(
            msg, self.on_layout_message, timeout_s=10.0, require_main_loop=True)

    def on_layout_message(self, reply):
        if reply.get_type() != dbus.lowlevel.MESSAGE_TYPE_METHOD_RETURN:
            self.query_error("layout_reply", "not a method return")
            return
        sig = reply.get_signature()
        self.result["layout_signature"] = sig
        try:
            args = reply.get_args_list()
            rev = plain(args[0])
            layout = args[1]
            self.result["layout"] = {"revision": rev, "raw": repr(layout)}
            ok_sig = sig == "u(ia{sv}av)"
            ok_layout, reason = check_layout(layout, 0, {}, 2)
            ok_rev = rev == 1
            self.check("GetLayout reply signature is u(ia{sv}av)", ok_sig, "signature=" + sig)
            self.check("GetLayout root parses as (ia{sv}av) with items 1 and 2",
                       ok_layout and ok_rev, reason + " revision=%d" % rev)
            self.expected["layout_reply"] = True
            self.received["layout_reply"] = True
            self.result["layout"]["children"] = plain(layout[2])
        except Exception as e:
            self.query_error("layout_reply", "parse failed: %r" % (e,))
        self.maybe_finish_queries()

    def on_watcher_property_reply(self, value):
        val = plain(value)
        self.check("mock watcher reports IsStatusNotifierHostRegistered=true", val is True, "value=%r" % (val,))
        self.expected["watcher_property"] = True
        self.received["watcher_property"] = True
        self.maybe_finish_queries()

    def on_sni_getall(self, props):
        keys = {str(k) for k in props.keys()}
        missing = EXPECTED_SNI_PROPS - keys
        self.result["sni_props"] = sorted(keys)
        props_plain = plain(props)
        icon = props_plain.get("IconPixmap")
        tooltip = props_plain.get("ToolTip")
        ok_icon = isinstance(icon, list) and len(icon) == 1 and len(icon[0]) == 3 and len(bytes(icon[0][2])) == 40 * 40 * 4
        ok_tooltip = (isinstance(tooltip, tuple) and len(tooltip) == 4 and tooltip[2] == "fix my embed")
        ok = not missing and ok_icon and ok_tooltip
        tip_desc = "none"
        if isinstance(tooltip, tuple) and len(tooltip) == 4:
            tip_desc = "icon=%r pixmaps=%d title=%r desc=%r" % (
                tooltip[0], len(tooltip[1]) if isinstance(tooltip[1], list) else -1,
                tooltip[2], tooltip[3])
        self.check("GetAll org.kde.StatusNotifierItem includes IconPixmap and ToolTip",
                   ok, "missing=%r icon_ok=%r tooltip=(%s)" % (sorted(missing), ok_icon, tip_desc))
        self.expected["sni_getall"] = True
        self.received["sni_getall"] = True
        self.maybe_finish_queries()

    def on_sni_icon(self, value):
        pixmaps = plain(value)
        ok = isinstance(pixmaps, list) and len(pixmaps) == 1 and len(pixmaps[0][2]) == 40 * 40 * 4
        self.check("Properties.Get IconPixmap returns 40x40 RGBA pixmap", ok,
                   "entries=%d" % (len(pixmaps) if isinstance(pixmaps, list) else -1))
        self.expected["sni_icon"] = True
        self.received["sni_icon"] = True
        self.maybe_finish_queries()

    def on_sni_tooltip(self, value):
        tip = plain(value)
        ok = (isinstance(tip, tuple) and len(tip) == 4 and tip[2] == "fix my embed" and
              isinstance(tip[1], list) and len(tip[1]) == 1 and len(tip[1][0][2]) == 40 * 40 * 4)
        self.check("Properties.Get ToolTip returns struct with pixmap and title", ok,
                   "fields=%r" % (tuple(type(x).__name__ for x in tip) if isinstance(tip, tuple) else tip,))
        self.expected["sni_tooltip"] = True
        self.received["sni_tooltip"] = True
        self.maybe_finish_queries()

    def on_menu_getall(self, props):
        values = plain(props)
        ok = values.get("Version") == 3
        self.check("GetAll com.canonical.dbusmenu returns Version=3", ok, repr(values))
        self.expected["menu_getall"] = True
        self.received["menu_getall"] = True
        self.maybe_finish_queries()

    def query_error(self, name, error):
        self.errors[name] = repr(error)
        self.check("D-Bus query %s succeeds" % name, False, repr(error))
        self.expected[name] = True
        self.received[name] = True
        self.maybe_finish_queries()

    def maybe_finish_queries(self):
        if self.done or self.quitting:
            return
        if all(self.received.get(k) for k in self.expected) and not self.errors:
            GLib.timeout_add(250, self.verify_alive_and_quit)

    def verify_alive_and_quit(self):
        if self.done:
            return False
        alive = self.app_proc.poll() is None
        self.check("app stays alive after tray queries", alive,
                   "pid=%d exit=%r" % (self.app_proc.pid, self.app_proc.poll()))
        if not alive:
            self.finish()
            return False
        self.quitting = True
        try:
            menu = dbus.Interface(
                self.dbus_bus.get_object(self.query_dest, "/MenuBar", introspect=False), MENU_IFACE)
            menu.Event(dbus.Int32(2), "clicked", reply_handler=self.on_quit_reply,
                       error_handler=lambda e: self.query_error("quit_event", e), timeout=3.0)
        except Exception as e:
            self.query_error("quit_event", e)
        GLib.timeout_add(3000, self.on_quit_timeout)
        return False

    def on_quit_reply(self, *args):
        self.result["quit_event_replied"] = True

    def on_quit_timeout(self):
        if not self.done and self.app_proc.poll() is None:
            self.check("app exits on menu Quit event", False, "still running after 3s")
            self.finish()
        return False

    def on_app_exit(self, pid, status):
        code = os.waitstatus_to_exitcode(status)
        self.result["app_exit"] = code
        if self.done:
            return
        if not self.quitting:
            self.check("app exits before tray checks complete", False, "exit=%r" % (code,))
            self.finish()
            return
        self.check("app exits cleanly on menu Quit", code == 0, "exit=%r" % (code,))
        self.finish()

    def on_deadline(self):
        if not self.done:
            self.check("end-to-end test finishes before timeout", False,
                       "timeout=%ds received=%r errors=%r" % (self.timeout, self.received, self.errors))
            self.finish()
        return False

    # --- lifecycle and log checks -------------------------------------
    def finish(self):
        if self.done:
            return
        self.done = True
        if self.app_proc and self.app_proc.poll() is None:
            self.app_proc.terminate()
            try:
                self.app_proc.wait(timeout=2)
            except subprocess.TimeoutExpired:
                self.app_proc.kill()
                self.app_proc.wait(timeout=2)
            self.result["app_exit_after_terminate"] = self.app_proc.returncode
        for p in self.procs.values():
            if p.poll() is None:
                p.terminate()
                try:
                    p.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    p.kill()
                    p.wait(timeout=2)
        for f in [getattr(self, "monitor_file", None), getattr(self, "app_stdout", None),
                  getattr(self, "app_stderr", None)]:
            if f:
                f.flush()
                f.close()
        self.loop.quit()

    def validate_monitor_log(self):
        text = self.monitor_path.read_text(errors="replace") if self.monitor_path.exists() else ""
        lines = text.splitlines()
        sender = self.app_sender or ""
        def has(needle):
            return any(needle in line for line in lines)
        self.check("dbus-monitor saw RegisterStatusNotifierItem",
                   has("member=RegisterStatusNotifierItem"), self.monitor_path.name)
        self.check("dbus-monitor saw GetLayout(0,-1) method call",
                   has("interface=com.canonical.dbusmenu; member=GetLayout"), "")
        self.check("dbus-monitor saw NewIcon signal from app",
                   has("interface=org.kde.StatusNotifierItem; member=NewIcon") and has("sender=" + sender),
                   "sender=" + sender)
        self.check("dbus-monitor saw NewToolTip signal from app",
                   has("interface=org.kde.StatusNotifierItem; member=NewToolTip") and has("sender=" + sender),
                   "sender=" + sender)
        self.check("dbus-monitor saw PropertiesChanged signals from app",
                   sum(1 for l in lines if "interface=org.freedesktop.DBus.Properties; member=PropertiesChanged" in l and "sender=" + sender in l) >= 2,
                   "count=%d" % sum(1 for l in lines if "interface=org.freedesktop.DBus.Properties; member=PropertiesChanged" in l))
        self.check("dbus-monitor saw no D-Bus error replies", not any(l.startswith("error ") for l in lines),
                   "error lines=%d" % sum(1 for l in lines if l.startswith("error ")))

    def run(self):
        GLib.timeout_add_seconds(self.timeout, self.on_deadline)
        try:
            self.start_daemon()
            self.start_xvfb()
            self.start_monitor()
            self.start_watcher()
            self.start_app()
            self.loop.run()
        except Exception as e:
            self.check("test harness setup", False, repr(e))
            self.finish()
        if getattr(self, "monitor_path", None):
            self.validate_monitor_log()
        stderr_path = getattr(self, "app_stderr_path", None)
        if stderr_path and stderr_path.exists():
            self.result["app_stderr"] = stderr_path.read_text(errors="replace")
        self.result["checks"] = self.checks
        self.result["failures"] = self.failures
        self.result["passed"] = not self.failures
        return 0 if not self.failures else 1


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--app", required=True, help="path to the Linux fix-my-embed binary")
    ap.add_argument("--timeout", type=int, default=45)
    ap.add_argument("--outdir", default=tempfile.mkdtemp(prefix="fme-statusnotifier-"))
    args = ap.parse_args()
    test = TrayTest(os.path.abspath(args.app), args.timeout, args.outdir)
    code = test.run()
    print(json.dumps(test.result, indent=2, default=str))
    sys.exit(code)


if __name__ == "__main__":
    main()
