// Runs inside KWin while Desktop Migu is open. Wayland hides the pointer and
// other windows from clients, so this reports both over D-Bus. It sends
// geometry only: no titles, application names or window contents.
"use strict";
const SERVICE = "@SERVICE@";
const PATH = "/net/mercen/Migu/KWin";
const INTERFACE = "net.mercen.Migu.KWin";
const PID = Number("@PID@");

const connections = [];
let stopped = false;

function listen(object, name, handler) {
    const signal = object[name];
    if (!signal || typeof signal.connect !== "function") {
        return;
    }
    signal.connect(handler);
    connections.push([object, name, handler]);
}

// Migu was killed without unloading this script. Go quiet for good.
function stop() {
    stopped = true;
    for (const [object, name, handler] of connections.splice(0)) {
        try {
            object[name].disconnect(handler);
        } catch (error) {
            // The window is already gone, and its connections with it.
        }
    }
}

// Sends the newest state at most once per interval, with one call in flight.
// Nothing runs while nothing changes.
function channel(method, interval, read) {
    const timer = new QTimer();
    timer.singleShot = true;
    let dirty = false;
    let waiting = false;
    let sent = 0;
    let missed = 0;
    let last = null;

    function flush() {
        if (stopped || !dirty) {
            return;
        }
        if (waiting) {
            if (Date.now() - sent < 1000) {
                timer.start(interval);
                return;
            }
            missed += 1;
            if (missed >= 20) {
                stop();
                return;
            }
        }
        dirty = false;
        const text = read();
        if (text === last && !waiting) {
            return;
        }
        last = text;
        waiting = true;
        sent = Date.now();
        callDBus(SERVICE, PATH, INTERFACE, method, text, () => {
            waiting = false;
            missed = 0;
        });
        timer.start(interval);
    }
    timer.timeout.connect(flush);
    return () => {
        if (stopped) {
            return;
        }
        dirty = true;
        if (!timer.active) {
            flush();
        }
    };
}

function rect(r) {
    return [r.x, r.y, r.width, r.height];
}

function onCurrentDesktop(window) {
    const activities = window.activities || [];
    if (activities.length && !activities.includes(workspace.currentActivity)) {
        return false;
    }
    const desktops = window.desktops || [];
    if (!desktops.length) {
        return true;
    }
    const current = typeof workspace.currentDesktopForScreen === "function"
        ? workspace.currentDesktopForScreen(window.output)
        : workspace.currentDesktop;
    return desktops.some((desktop) => desktop.id === (current || workspace.currentDesktop).id);
}

function describe(window) {
    const own = window.pid === PID;
    // Layer surfaces also count as normal windows, but cannot be moved.
    const normal = window.normalWindow && (window.moveable || window.fullScreen);
    let kind;
    if (own) {
        kind = normal ? "tutorial" : "overlay";
    } else if (normal) {
        kind = "window";
    } else if (window.dialog || window.utility || window.dock) {
        kind = "cover";
    } else {
        return null;
    }
    return {
        id: String(window.internalId),
        kind: kind,
        // Points in the tutorial count from below its title bar.
        rect: rect(kind === "tutorial" ? window.clientGeometry : window.frameGeometry),
        fullscreen: Boolean(window.fullScreen),
    };
}

function snapshot() {
    const active = workspace.activeScreen;
    const outputs = workspace.screens.map((screen) => ({
        name: screen.name,
        active: Boolean(active) && screen.name === active.name,
        scale: screen.devicePixelRatio,
        area: rect(workspace.clientArea(KWin.MaximizeArea, screen, workspace.currentDesktop)),
    }));
    const windows = [];
    const stack = workspace.stackingOrder;
    for (let i = stack.length - 1; i >= 0; i--) {
        const window = stack[i];
        if (!window || window.deleted || window.minimized || window.hidden
            || window.hiddenByShowDesktop || !onCurrentDesktop(window)) {
            continue;
        }
        const entry = describe(window);
        if (entry) {
            windows.push(entry);
        }
    }
    return JSON.stringify({ outputs: outputs, windows: windows });
}

const cursorChanged = channel("Cursor", 8, () => {
    const p = workspace.cursorPos;
    return p.x + " " + p.y;
});
const windowsChanged = channel("Windows", 8, snapshot);

function watch(window) {
    for (const name of ["frameGeometryChanged", "minimizedChanged", "fullScreenChanged",
        "desktopsChanged", "activitiesChanged", "outputChanged", "hiddenChanged",
        "hiddenByShowDesktopChanged"]) {
        listen(window, name, windowsChanged);
    }
}

// Forget closed windows, or their handlers would pile up in a long session.
function forget(window) {
    for (let i = connections.length - 1; i >= 0; i--) {
        if (connections[i][0] === window) {
            connections.splice(i, 1);
        }
    }
    windowsChanged();
}

workspace.stackingOrder.forEach(watch);
listen(workspace, "windowAdded", (window) => {
    watch(window);
    windowsChanged();
});
listen(workspace, "windowRemoved", forget);
for (const name of ["stackingOrderChanged", "currentDesktopChanged", "currentActivityChanged",
    "screensChanged", "virtualScreenGeometryChanged", "showingDesktopChanged"]) {
    listen(workspace, name, windowsChanged);
}
listen(workspace, "cursorPosChanged", cursorChanged);
windowsChanged();
cursorChanged();
