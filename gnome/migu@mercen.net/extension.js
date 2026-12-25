// Wayland hides the pointer and other windows from applications. This tells
// Desktop Migu, and no other program, where they are and whether the primary
// mouse button is down. Titles, names and contents stay here.
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

const APP_ID = 'net.mercen.migu';
const BUS_NAME = 'net.mercen.migu.Shell';
const PATH = '/net/mercen/migu/Shell';

// Keep it equal to src/desktop/linux/shell.rs.
const INTERFACE = `
<node>
  <interface name="net.mercen.migu.Shell">
    <method name="Pointer">
      <arg type="i" direction="out" name="x"/>
      <arg type="i" direction="out" name="y"/>
      <arg type="u" direction="out" name="buttons"/>
    </method>
    <method name="Windows">
      <arg type="a(tiiiibb)" direction="out" name="windows"/>
    </method>
    <method name="ShowMenu">
      <arg type="a(sssi)" direction="in" name="menu"/>
    </method>
    <signal name="Chosen">
      <arg type="s" name="item"/>
    </signal>
  </interface>
</node>`;

export default class MiguExtension extends Extension {
    enable() {
        this._pets = new Map();
        this._trusted ??= new Set();
        this._service = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
        this._service.export(Gio.DBus.session, PATH);
        this._name = Gio.DBus.session.own_name(
            BUS_NAME, Gio.BusNameOwnerFlags.NONE, null, null);
        this._created = global.display.connect('window-created',
            (_display, window) => this._adopt(window));
        for (const actor of global.get_window_actors())
            this._adopt(actor.meta_window);

        // Unlocking the screen is no reason to call her back.
        const returning = this._locked;
        this._locked = false;
        if (returning)
            return;
        // Whether she comes at login is up to her own setting.
        if (!Main.layoutManager._startingUp)
            this._launch();
    }

    // Extensions are also disabled while the screen is locked. The app keeps
    // calling and shows its menu again afterwards. Otherwise it leaves too.
    disable() {
        this._locked = Main.sessionMode.isLocked;
        if (!this._locked) {
            this._trusted = null;
            Gio.DBus.session.emit_signal(null, PATH, BUS_NAME, 'Chosen',
                new GLib.Variant('(s)', ['leave']));
        }
        this._hideMenu();
        global.display.disconnect(this._created);
        this._created = null;
        // The same windows survive a screen lock and are adopted again on unlock.
        for (const [window, handler] of this._pets)
            window.disconnect(handler);
        this._pets = null;
        this._over = null;
        Gio.DBus.session.unown_name(this._name);
        this._name = null;
        this._service.unexport();
        this._service = null;
    }

    // If she is already here in a window, the app notices the extension and moves
    // to the desktop by itself.
    _launch() {
        if (global.get_window_actors().some(actor => this._own(actor.meta_window)))
            return;
        const app = Shell.AppSystem.get_default().lookup_app(`${APP_ID}.desktop`);
        try {
            // She may be hidden. Opening the app again would add one more of her.
            const context = global.create_app_launch_context(0, -1);
            context.setenv('MIGU_CALLED', '1');
            app?.get_app_info().launch([], context);
        } catch (e) {
            console.error(`Desktop Migu did not start: ${e.message}`);
        }
    }

    _own(window) {
        return window.get_wm_class() === APP_ID;
    }

    // She lives on the desktop, not on the workspace where she started. Her
    // tutorial is a normal window and stays where it is.
    _adopt(window) {
        if (!this._pets.has(window) && this._own(window) &&
            window.get_window_type() === Meta.WindowType.UTILITY) {
            window.stick();
            const handler = window.connect('unmanaged', () => this._pets.delete(window));
            this._pets.set(window, handler);
        }
    }

    // The app opens her window to clicks only while the pointer is on her. The
    // Shell does not notice that by itself and would still send the first click
    // to whatever was there before. A new layout makes it look again.
    _aim(x, y) {
        if (!this._pets.size)
            return;
        const hit = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y);
        let over = null;
        for (const pet of this._pets.keys()) {
            const actor = pet.get_compositor_private();
            if (hit && actor?.contains(hit))
                over = pet;
        }
        if (over !== this._over)
            (over ?? this._over)?.get_compositor_private()?.queue_relayout();
        this._over = over;
    }

    // Only the installed app gets an answer. It stays trusted while it runs,
    // even if an update replaces its file.
    _answer(invocation, reply) {
        const sender = invocation.get_sender();
        const finish = () => {
            // The extension may have stopped in the meantime.
            if (this._service && this._trusted?.has(sender)) {
                invocation.return_value(reply(sender));
            } else {
                invocation.return_dbus_error('org.freedesktop.DBus.Error.AccessDenied',
                    'The Shell extension only answers the installed app');
            }
        };
        if (this._trusted.has(sender)) {
            finish();
            return;
        }
        Gio.DBus.session.call('org.freedesktop.DBus', '/org/freedesktop/DBus',
            'org.freedesktop.DBus', 'GetConnectionUnixProcessID',
            new GLib.Variant('(s)', [sender]), null, Gio.DBusCallFlags.NONE, -1, null,
            (bus, result) => {
                try {
                    const [pid] = bus.call_finish(result).deepUnpack();
                    if (this._isApp(pid))
                        this._trusted?.add(sender);
                } catch {
                    // It has left already, or its program cannot be read.
                }
                finish();
            });
    }

    _isApp(pid) {
        const app = Shell.AppSystem.get_default().lookup_app(`${APP_ID}.desktop`);
        if (!app)
            return false;
        const [, [command]] = GLib.shell_parse_argv(app.get_app_info().get_commandline());
        const program = GLib.find_program_in_path(command.replaceAll('%%', '%'));
        const id = path => Gio.File.new_for_path(path)
            .query_info('id::file', Gio.FileQueryInfoFlags.NONE, null)
            .get_attribute_string('id::file');
        return !!program && id(program) === id(`/proc/${pid}/exe`);
    }

    PointerAsync(_, invocation) {
        this._answer(invocation, () => {
            const [x, y, state] = global.get_pointer();
            this._aim(x, y);
            const scale = this._scale();
            // Which other buttons and keys are held is none of her business.
            return new GLib.Variant('(iiu)', [Math.round(x * scale), Math.round(y * scale),
                state & Clutter.ModifierType.BUTTON1_MASK]);
        });
    }

    WindowsAsync(_, invocation) {
        this._answer(invocation, () =>
            new GLib.Variant('(a(tiiiibb))', [this._windows()]));
    }

    // Xwayland has its own, larger pixels on a scaled display. Her window knows
    // how many of them make up one of the stage.
    _scale() {
        const window = this._pets.keys().next().value ?? global.get_window_actors()
            .map(actor => actor.meta_window).find(each => this._own(each));
        const frame = window?.get_frame_rect();
        if (frame?.width && window.stage_to_protocol_rect)
            this._factor = window.stage_to_protocol_rect(frame).width / frame.width;
        return this._factor ?? 1;
    }

    // From front to back, in the pixels of Xwayland.
    _windows() {
        const scale = this._scale();
        const windows = [];
        for (const actor of global.get_window_actors().reverse()) {
            const window = actor.meta_window;
            const type = window.get_window_type();
            if (window.is_override_redirect() || window.minimized ||
                type === Meta.WindowType.DESKTOP || this._own(window) ||
                !window.showing_on_its_workspace() ||
                !window.located_on_workspace(
                    global.workspace_manager.get_active_workspace()))
                continue;
            const frame = window.get_frame_rect();
            const [x, y, width, height] = [frame.x, frame.y, frame.width, frame.height]
                .map(value => Math.round(value * scale));
            const fullscreen = window.is_fullscreen();
            windows.push([window.get_id(), x, y, width, height, fullscreen,
                fullscreen || type === Meta.WindowType.NORMAL]);
        }
        return windows;
    }

    // The app sends the whole menu again when a choice changes.
    ShowMenuAsync([entries], invocation) {
        this._answer(invocation, app => {
            this._showMenu(app, entries);
            return null;
        });
    }

    _showMenu(app, entries) {
        // Sending one home is only there while there are several.
        const layout = entries.map(([id]) => id).join();
        if (this._app !== app || this._layout !== layout) {
            this._hideMenu();
            this._app = app;
            this._layout = layout;
            this._addMenu(entries);
            this._watch = Gio.DBus.session.watch_name(app,
                Gio.BusNameWatcherFlags.NONE, null, () => this._hideMenu());
        }
        for (const [id, label, , state] of entries)
            this._items.get(id)?.show(state, label);
    }

    _addMenu(entries) {
        this._button = new PanelMenu.Button(0.5, this.metadata.name);
        this._button.add_child(new St.Icon({
            gicon: Gio.icon_new_for_string(`${this.path}/icon.png`),
            style_class: 'system-status-icon',
        }));
        this._items = new Map();
        const groups = new Map();
        for (const [id, label, group, state] of entries) {
            let {menu} = this._button;
            if (group) {
                if (!groups.has(group)) {
                    groups.set(group, new PopupMenu.PopupSubMenuMenuItem(group));
                    menu.addMenuItem(groups.get(group));
                }
                ({menu} = groups.get(group));
            }
            if (!id)
                menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
            else if (state < 0)
                this._action(menu, id, label);
            else
                menu.addMenuItem(group ? this._option(id, label) : this._switch(id, label));
        }
        Main.panel.addToStatusArea(this.uuid, this._button);
    }

    // The update item says how far it has come, and waits while it is busy.
    _action(menu, id, label) {
        const item = menu.addAction(label, () => this._choose(id));
        this._items.set(id, {
            show: (state, text) => {
                item.label.text = text;
                item.setSensitive(state !== -2);
            },
        });
    }

    // One of several, such as a size.
    _option(id, label) {
        const item = new PopupMenu.PopupMenuItem(label);
        item.connect('activate', () => this._choose(id));
        this._items.set(id, {
            show: state => item.setOrnament(
                state ? PopupMenu.Ornament.DOT : PopupMenu.Ornament.NONE),
        });
        return item;
    }

    // The app decides, and answers with the state it has settled on. That moves
    // the switch too, so only a different state is a choice.
    _switch(id, label) {
        let current = false;
        const item = new PopupMenu.PopupSwitchMenuItem(label, current);
        item.connect('toggled', (_item, state) => {
            if (state !== current)
                this._choose(id);
        });
        this._items.set(id, {
            show: state => {
                current = state === 1;
                item.setToggleState(current);
            },
        });
        return item;
    }

    _hideMenu() {
        if (this._watch)
            Gio.DBus.session.unwatch_name(this._watch);
        this._button?.destroy();
        this._watch = this._button = this._items = this._app = null;
    }

    _choose(item) {
        Gio.DBus.session.emit_signal(this._app, PATH, BUS_NAME, 'Chosen',
            new GLib.Variant('(s)', [item]));
    }
}
