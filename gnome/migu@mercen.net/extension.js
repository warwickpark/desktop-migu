// Wayland hides the pointer and other windows from applications. This tells
// Desktop Migu where they are, and nothing else: no titles, names or contents.
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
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
      <arg type="s" direction="in" name="sound"/>
      <arg type="s" direction="in" name="website"/>
      <arg type="s" direction="in" name="quit"/>
      <arg type="b" direction="in" name="on"/>
    </method>
    <signal name="Chosen">
      <arg type="s" name="item"/>
    </signal>
  </interface>
</node>`;

export default class MiguExtension extends Extension {
    enable() {
        this._service = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
        this._service.export(Gio.DBus.session, PATH);
        this._name = Gio.DBus.session.own_name(
            BUS_NAME, Gio.BusNameOwnerFlags.NONE, null, null);
        this._created = global.display.connect('window-created',
            (_display, window) => this._adopt(window));
        for (const actor of global.get_window_actors())
            this._adopt(actor.meta_window);
    }

    // Extensions are also disabled while the screen is locked. The app keeps
    // calling and shows its menu again afterwards.
    disable() {
        this._hideMenu();
        global.display.disconnect(this._created);
        this._created = null;
        this._pet = null;
        this._over = false;
        Gio.DBus.session.unown_name(this._name);
        this._name = null;
        this._service.unexport();
        this._service = null;
    }

    _own(window) {
        return window.get_wm_class() === APP_ID;
    }

    // She lives on the desktop, not on the workspace where she started. Her
    // tutorial is a normal window and stays where it is.
    _adopt(window) {
        if (this._own(window) &&
            window.get_window_type() === Meta.WindowType.UTILITY) {
            window.stick();
            this._pet = window;
        }
    }

    // The app opens her window to clicks only while the pointer is on her. The
    // Shell does not notice that by itself and would still send the first click
    // to whatever was there before. A new layout makes it look again.
    _aim(x, y) {
        const actor = this._pet?.get_compositor_private();
        const hit = actor &&
            global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y);
        const over = !!hit && actor.contains(hit);
        if (over !== this._over)
            actor?.queue_relayout();
        this._over = over;
    }

    Pointer() {
        const [x, y, buttons] = global.get_pointer();
        this._aim(x, y);
        return [x, y, buttons];
    }

    // From front to back, in stage pixels.
    Windows() {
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
            const {x, y, width, height} = window.get_frame_rect();
            const fullscreen = window.is_fullscreen();
            windows.push([window.get_id(), x, y, width, height, fullscreen,
                fullscreen || type === Meta.WindowType.NORMAL]);
        }
        return windows;
    }

    // The app asks for this only if nothing shows its usual tray icon.
    ShowMenuAsync([sound, website, quit, on], invocation) {
        const app = invocation.get_sender();
        if (this._app !== app) {
            this._hideMenu();
            this._app = app;
            this._addMenu(sound, website, quit, on);
            this._watch = Gio.DBus.session.watch_name(app,
                Gio.BusNameWatcherFlags.NONE, null, () => this._hideMenu());
        } else {
            this._on = on;
            this._sound.setToggleState(on);
        }
        invocation.return_value(null);
    }

    _addMenu(sound, website, quit, on) {
        this._button = new PanelMenu.Button(0.5, this.metadata.name);
        this._button.add_child(new St.Icon({
            gicon: Gio.icon_new_for_string(`${this.path}/icon.png`),
            style_class: 'system-status-icon',
        }));
        const {menu} = this._button;
        // The app decides, and answers with the state it has settled on. That
        // moves the switch too, so only a different state is a choice.
        this._on = on;
        this._sound = new PopupMenu.PopupSwitchMenuItem(sound, on);
        this._sound.connect('toggled', (_item, state) => {
            if (state !== this._on)
                this._choose('sound');
        });
        menu.addMenuItem(this._sound);
        menu.addAction(website, () => this._choose('website'));
        menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        menu.addAction(quit, () => this._choose('quit'));
        Main.panel.addToStatusArea(this.uuid, this._button);
    }

    _hideMenu() {
        if (this._watch)
            Gio.DBus.session.unwatch_name(this._watch);
        this._button?.destroy();
        this._watch = this._button = this._sound = this._app = null;
    }

    _choose(item) {
        Gio.DBus.session.emit_signal(this._app, PATH, BUS_NAME, 'Chosen',
            new GLib.Variant('(s)', [item]));
    }
}
