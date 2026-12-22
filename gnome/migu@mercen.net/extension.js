// Wayland hides the pointer and other windows from applications. This tells
// Desktop Migu where they are, and nothing else: no titles, names or contents.
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as MessageTray from 'resource:///org/gnome/shell/ui/messageTray.js';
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

// The Shell loads this extension from a package that holds no program. The
// script beside this file builds and installs it.
const SETUP = {
    ko: ['밐빵이 앱을 설치해 주세요',
        '확장은 준비됐어요. 설치 스크립트를 실행하면 밐빵이가 나타나요.',
        '터미널에서 설치', '명령 복사'],
    en: ['Install the Desktop Migu app',
        'The extension is ready. Run the install script and Migu will appear.',
        'Install in Terminal', 'Copy Command'],
    ja: ['ふわのアプリをインストールしてください',
        '拡張機能の準備ができました。スクリプトを実行すると、ふわが現れます。',
        '端末でインストール', 'コマンドをコピー'],
    zh: ['请安装 Fufu 应用',
        '扩展已就绪。运行安装脚本后，Fufu 就会出现。',
        '在终端中安装', '复制命令'],
};

export default class MiguExtension extends Extension {
    enable() {
        this._pets = new Set();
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
        // Tray icons and Xwayland are only there once the Shell has started.
        if (Main.layoutManager._startingUp) {
            this._started = Main.layoutManager.connect('startup-complete', () => {
                this._stopWaiting();
                this._launch();
            });
        } else {
            this._launch();
        }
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
        this._stopWaiting();
        this._notice?.destroy();
        this._hideMenu();
        global.display.disconnect(this._created);
        this._created = null;
        this._pets = null;
        this._over = null;
        Gio.DBus.session.unown_name(this._name);
        this._name = null;
        this._service.unexport();
        this._service = null;
    }

    // If she is already here, the app notices and does nothing.
    _launch() {
        const apps = Shell.AppSystem.get_default();
        const app = apps.lookup_app(`${APP_ID}.desktop`);
        if (app) {
            try {
                // Opening the app again would add one more of her.
                const context = global.create_app_launch_context(0, -1);
                context.setenv('MIGU_CALLED', '1');
                app.get_app_info().launch([], context);
            } catch (e) {
                console.error(`Desktop Migu did not start: ${e.message}`);
            }
            return;
        }
        this._installed = apps.connect('installed-changed', () => {
            if (!apps.lookup_app(`${APP_ID}.desktop`))
                return;
            this._stopWaiting();
            this._notice?.destroy();
            this._launch();
        });
        this._askToInstall();
    }

    _stopWaiting() {
        if (this._started)
            Main.layoutManager.disconnect(this._started);
        if (this._installed)
            Shell.AppSystem.get_default().disconnect(this._installed);
        this._started = this._installed = null;
    }

    _askToInstall() {
        const language = GLib.get_language_names()[0].slice(0, 2);
        const [title, body, install, copy] = SETUP[language] ?? SETUP.en;
        const command = `sh ${GLib.shell_quote(`${this.path}/install.sh`)}`;
        const gicon = Gio.icon_new_for_string(`${this.path}/icon.png`);
        const source = new MessageTray.Source({title: this.metadata.name, icon: gicon});
        Main.messageTray.add(source);
        // It stays on screen until it is answered or closed.
        this._notice = new MessageTray.Notification({
            source, title, body, gicon,
            urgency: MessageTray.Urgency.CRITICAL,
        });
        this._notice.connect('destroy', () => (this._notice = null));
        this._notice.addAction(install, () => {
            try {
                Gio.AppInfo.create_from_commandline(command, this.metadata.name,
                    Gio.AppInfoCreateFlags.NEEDS_TERMINAL)
                    .launch([], global.create_app_launch_context(0, -1));
            } catch (e) {
                // No terminal that GLib knows. The command works in any other.
                Main.notifyError(this.metadata.name, command);
            }
        });
        this._notice.addAction(copy, () => St.Clipboard.get_default()
            .set_text(St.ClipboardType.CLIPBOARD, command));
        source.addNotification(this._notice);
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
            this._pets.add(window);
            window.connect('unmanaged', () => this._pets?.delete(window));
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
        for (const pet of this._pets) {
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
            const [x, y, buttons] = global.get_pointer();
            this._aim(x, y);
            return new GLib.Variant('(iiu)', [x, y, buttons]);
        });
    }

    WindowsAsync(_, invocation) {
        this._answer(invocation, () =>
            new GLib.Variant('(a(tiiiibb))', [this._windows()]));
    }

    // From front to back, in stage pixels.
    _windows() {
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

    // The app asks for this only if nothing shows its usual tray icon. It sends
    // the whole menu again when a choice changes.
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
        for (const [id, , , state] of entries)
            this._items.get(id)?.show(state === 1);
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
                menu.addAction(label, () => this._choose(id));
            else
                menu.addMenuItem(group ? this._option(id, label) : this._switch(id, label));
        }
        Main.panel.addToStatusArea(this.uuid, this._button);
    }

    // One of several, such as a size.
    _option(id, label) {
        const item = new PopupMenu.PopupMenuItem(label);
        item.connect('activate', () => this._choose(id));
        this._items.set(id, {
            show: on => item.setOrnament(
                on ? PopupMenu.Ornament.DOT : PopupMenu.Ornament.NONE),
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
            show: on => {
                current = on;
                item.setToggleState(on);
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
