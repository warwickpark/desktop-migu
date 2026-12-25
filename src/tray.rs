//! The menu bar or notification area. It is the one control that stays
//! within reach once she has no window and no Dock or taskbar icon.
use crate::{
    settings::{SIZES, Settings},
    strings::{Language, PRODUCT},
    update::{self, Status},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Add,
    Remove,
    ToggleSound,
    ToggleSanta,
    SetSize(u16),
    ToggleStartup,
    Update,
    /// Lets a background update task refresh the native menu on the UI loop.
    UpdateReady,
    /// The Shell extension has come while she is in a window.
    #[cfg(target_os = "linux")]
    ToDesktop,
    Quit,
}

pub type Proxy = winit::event_loop::EventLoopProxy<Command>;

fn size_options(language: Language, current: u16) -> impl Iterator<Item = (u16, String, bool)> {
    SIZES
        .into_iter()
        .zip(language.strings().sizes)
        .map(move |(percent, name)| (percent, format!("{name} ({percent}%)"), percent == current))
}

fn version_text(version: [u32; 3]) -> String {
    format!("{}.{}.{}", version[0], version[1], version[2])
}

fn update_item(language: Language, status: Status) -> (String, bool) {
    let text = language.strings();
    match status {
        Status::Checking => (text.update_checking.into(), false),
        Status::Current => (text.update_current.into(), true),
        Status::Available(version) => (
            text.update_available
                .replace("{version}", &version_text(version)),
            true,
        ),
        Status::Installing => (text.update_installing.into(), false),
        Status::CheckFailed => (text.update_failed.into(), true),
        Status::InstallFailed => (text.update_install_failed.into(), true),
        Status::Manual(version) => (
            text.update_manual
                .replace("{version}", &version_text(version)),
            true,
        ),
    }
}

pub const WEBSITE: &str = "https://migu.mercen.net";

pub(crate) fn open_url(url: &'static str) {
    use std::process::Command;

    // Some desktop launchers wait for the browser to close.
    std::thread::spawn(move || {
        #[cfg(target_os = "macos")]
        let mut opener = Command::new("/usr/bin/open");
        #[cfg(windows)]
        let mut opener = {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let mut cmd = Command::new("cmd.exe");
            cmd.creation_flags(CREATE_NO_WINDOW)
                .args(["/D", "/C", "start", ""]);
            cmd
        };
        #[cfg(not(any(target_os = "macos", windows)))]
        let mut opener = Command::new("xdg-open");

        match opener.arg(url).status() {
            Ok(status) if status.success() => {}
            Ok(status) => eprintln!("Could not open {PRODUCT} website: {status}"),
            Err(err) => eprintln!("Could not open {PRODUCT} website: {err}"),
        }
    });
}

// The menu bar tints this mask. Regenerate from assets/icons/tray-macos.svg with
// sips -s format png assets/icons/tray-macos.svg --out assets/icons/tray-macos@2x.png
#[cfg(any(target_os = "macos", test))]
const MENU_TEMPLATE: &[u8] = include_bytes!("../assets/icons/tray-macos@2x.png");

fn read_rgba(png: &[u8]) -> anyhow::Result<(png::OutputInfo, Vec<u8>)> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info()?;
    let mut source = vec![0; reader.output_buffer_size().unwrap_or_default()];
    let info = reader.next_frame(&mut source)?;
    anyhow::ensure!(
        info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight,
        "The tray icon must be 8-bit RGBA"
    );
    Ok((info, source))
}

/// Scale the full-color app portrait for Windows and Linux.
#[cfg(any(not(target_os = "macos"), test))]
fn portrait(size: usize) -> anyhow::Result<Vec<u8>> {
    let (info, source) = read_rgba(include_bytes!("../assets/icons/icon.png"))?;
    let (w, h) = (info.width as usize, info.height as usize);
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let rows = y * h / size..((y + 1) * h).div_ceil(size);
            let columns = x * w / size..((x + 1) * w).div_ceil(size);
            let area = (rows.len() * columns.len()) as f32;
            let mut sum = [0.; 4];
            for row in rows {
                for p in source[(row * w + columns.start) * 4..][..columns.len() * 4].chunks(4) {
                    let a = p[3] as f32 / 255.;
                    for k in 0..3 {
                        sum[k] += p[k] as f32 * a;
                    }
                    sum[3] += a;
                }
            }
            let a = sum[3].max(1e-6);
            out.extend([sum[0] / a, sum[1] / a, sum[2] / a].map(|v| v.round() as u8));
            out.push((sum[3] / area * 255.).round() as u8);
        }
    }
    Ok(out)
}

#[cfg(any(target_os = "macos", windows))]
mod native {
    use super::*;
    use anyhow::Result;
    use std::sync::Arc;
    use tray_icon::{
        Icon, TrayIcon, TrayIconBuilder,
        menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
    };

    pub struct Tray {
        _icon: TrayIcon,
        language: Language,
        menu: Menu,
        preferences: Submenu,
        remove: MenuItem,
        update: MenuItem,
        sound: CheckMenuItem,
        santa: CheckMenuItem,
        sizes: Vec<(u16, CheckMenuItem)>,
        startup: CheckMenuItem,
    }

    impl Tray {
        pub fn new(
            language: Language,
            settings: Settings,
            start_on_login: bool,
            proxy: Proxy,
        ) -> Result<Self> {
            let text = language.strings();
            let sound = CheckMenuItem::new(text.sound, true, settings.sound, None);
            let santa = CheckMenuItem::new(text.santa, true, true, None);
            let startup = CheckMenuItem::new(text.start_on_login, true, start_on_login, None);
            let size = Submenu::new(text.size, true);
            let mut sizes = Vec::new();
            for (percent, label, checked) in size_options(language, settings.size_percent) {
                let item = CheckMenuItem::new(label, true, checked, None);
                size.append(&item)?;
                sizes.push((percent, item));
            }
            let preferences = Submenu::new(text.settings, true);
            preferences.append_items(&[&size, &sound, &startup])?;
            let remove = MenuItem::new(text.remove, true, None);
            let version = MenuItem::new(format!("{PRODUCT} v{}", update::VERSION), false, None);
            let (update_text, update_enabled) = update_item(language, Status::Checking);
            let update = MenuItem::new(update_text, update_enabled, None);
            let website = MenuItem::new(text.website, true, None);
            let quit = MenuItem::new(text.quit, true, None);
            let menu = Menu::new();
            menu.append_items(&[
                &version,
                &update,
                &PredefinedMenuItem::separator(),
                &preferences,
                &website,
                &PredefinedMenuItem::separator(),
                &quit,
            ])?;
            let size_ids: Vec<_> = sizes
                .iter()
                .map(|(percent, item)| (item.id().clone(), *percent))
                .collect();
            let remove_id = remove.id().clone();
            let update_id = update.id().clone();
            let login = startup.id().clone();
            let santa_toggle = santa.id().clone();
            let website = website.id().clone();
            let (toggle, quit) = (sound.id().clone(), quit.id().clone());
            MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                let command = if event.id == remove_id {
                    Command::Remove
                } else if event.id == update_id {
                    Command::Update
                } else if event.id == toggle {
                    Command::ToggleSound
                } else if event.id == santa_toggle {
                    Command::ToggleSanta
                } else if event.id == login {
                    Command::ToggleStartup
                } else if let Some((_, percent)) = size_ids.iter().find(|(id, _)| id == &event.id) {
                    Command::SetSize(*percent)
                } else if event.id == website {
                    return open_url(WEBSITE);
                } else if event.id == quit {
                    Command::Quit
                } else {
                    return;
                };
                let _ = proxy.send_event(command);
            })));
            let builder = TrayIconBuilder::new()
                .with_menu(Box::new(menu.clone()))
                .with_tooltip(PRODUCT);
            #[cfg(target_os = "macos")]
            let builder = {
                let (info, pixels) = read_rgba(MENU_TEMPLATE)?;
                let icon = Icon::from_rgba_with_scale(pixels, info.width, info.height, 2.0)?;
                builder.with_icon_templated(icon)
            };
            #[cfg(windows)]
            let builder = builder.with_icon(Icon::from_rgba(portrait(32)?, 32, 32)?);
            let icon = builder.build()?;
            Ok(Self {
                _icon: icon,
                language,
                menu,
                preferences,
                remove,
                update,
                sound,
                santa,
                sizes,
                startup,
            })
        }

        pub fn set_state(
            &self,
            settings: Settings,
            start_on_login: bool,
            multiple: bool,
            status: Status,
            santa: Option<bool>,
        ) {
            let items = self.menu.items();
            let visible = items.iter().any(|item| item.id() == self.remove.id());
            if multiple != visible {
                let result = if multiple {
                    // Keep Quit last, next to the command that sends just one home.
                    self.menu.insert(&self.remove, items.len() - 1)
                } else {
                    self.menu.remove(&self.remove)
                };
                if let Err(error) = result {
                    eprintln!("Could not update the tray menu: {error}");
                }
            }
            let (text, enabled) = update_item(self.language, status);
            self.update.set_text(text);
            self.update.set_enabled(enabled);
            self.sound.set_checked(settings.sound);
            let items = self.preferences.items();
            let visible = items.iter().any(|item| item.id() == self.santa.id());
            if santa.is_some() != visible {
                let result = if santa.is_some() {
                    self.preferences.insert(&self.santa, 2)
                } else {
                    self.preferences.remove(&self.santa)
                };
                if let Err(error) = result {
                    eprintln!("Could not update the Santa menu item: {error}");
                }
            }
            if let Some(enabled) = santa {
                self.santa.set_checked(enabled);
            }
            self.startup.set_checked(start_on_login);
            for (percent, item) in &self.sizes {
                item.set_checked(*percent == settings.size_percent);
            }
        }
    }
}

// Linux desktops that show tray icons speak StatusNotifierItem over D-Bus.
#[cfg(target_os = "linux")]
mod native {
    use super::*;
    use crate::desktop::shell;
    use anyhow::Result;
    use ksni::{
        Icon, MenuItem,
        blocking::{Handle, TrayMethods},
        menu::{CheckmarkItem, StandardItem, SubMenu},
    };
    use std::sync::Mutex;

    pub struct Item {
        language: Language,
        settings: Settings,
        start_on_login: bool,
        multiple: bool,
        status: Status,
        santa: Option<bool>,
        icon: Vec<Icon>,
        proxy: Mutex<Proxy>,
    }

    impl Item {
        fn send(&self, command: Command) {
            if let Ok(proxy) = self.proxy.lock() {
                let _ = proxy.send_event(command);
            }
        }
    }

    impl ksni::Tray for Item {
        const MENU_ON_ACTIVATE: bool = true;

        fn id(&self) -> String {
            crate::strings::APP_ID.into()
        }
        fn title(&self) -> String {
            PRODUCT.into()
        }
        fn icon_pixmap(&self) -> Vec<Icon> {
            self.icon.clone()
        }
        fn menu(&self) -> Vec<MenuItem<Self>> {
            let text = self.language.strings();
            let (update_text, update_enabled) = update_item(self.language, self.status);
            let sizes = size_options(self.language, self.settings.size_percent)
                .map(|(percent, label, checked)| {
                    CheckmarkItem {
                        label,
                        checked,
                        activate: Box::new(move |item: &mut Self| {
                            item.send(Command::SetSize(percent))
                        }),
                        ..Default::default()
                    }
                    .into()
                })
                .collect();
            let mut preferences = vec![
                SubMenu {
                    label: text.size.into(),
                    submenu: sizes,
                    ..Default::default()
                }
                .into(),
                CheckmarkItem {
                    label: text.sound.into(),
                    checked: self.settings.sound,
                    activate: Box::new(|item: &mut Self| item.send(Command::ToggleSound)),
                    ..Default::default()
                }
                .into(),
                CheckmarkItem {
                    label: text.start_on_login.into(),
                    checked: self.start_on_login,
                    activate: Box::new(|item: &mut Self| item.send(Command::ToggleStartup)),
                    ..Default::default()
                }
                .into(),
            ];
            if let Some(enabled) = self.santa {
                preferences.insert(
                    2,
                    CheckmarkItem {
                        label: text.santa.into(),
                        checked: enabled,
                        activate: Box::new(|item: &mut Self| item.send(Command::ToggleSanta)),
                        ..Default::default()
                    }
                    .into(),
                );
            }
            let mut menu = vec![
                StandardItem {
                    label: format!("{PRODUCT} v{}", update::VERSION),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: update_text,
                    enabled: update_enabled,
                    activate: Box::new(|item: &mut Self| item.send(Command::Update)),
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                SubMenu {
                    label: text.settings.into(),
                    submenu: preferences,
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: text.website.into(),
                    activate: Box::new(|_| open_url(WEBSITE)),
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
            ];
            if self.multiple {
                menu.push(
                    StandardItem {
                        label: text.remove.into(),
                        activate: Box::new(|item: &mut Self| item.send(Command::Remove)),
                        ..Default::default()
                    }
                    .into(),
                );
            }
            menu.push(
                StandardItem {
                    label: text.quit.into(),
                    activate: Box::new(|item: &mut Self| item.send(Command::Quit)),
                    ..Default::default()
                }
                .into(),
            );
            menu
        }
    }

    pub enum Tray {
        Item(Handle<Item>),
        /// GNOME shows no tray icons by itself, so the extension has a menu.
        Panel(&'static std::sync::Arc<shell::Shell>, Language),
    }

    fn panel(
        language: Language,
        settings: Settings,
        start_on_login: bool,
        multiple: bool,
        status: Status,
        santa: Option<bool>,
    ) -> Vec<shell::Entry> {
        let text = language.strings();
        let item = |id: &str, label: &str, state| (id.into(), label.into(), String::new(), state);
        let (update_text, update_enabled) = update_item(language, status);
        let version = format!("{PRODUCT} v{}", update::VERSION);
        let mut menu = vec![
            item("version", &version, -2),
            item("update", &update_text, if update_enabled { -1 } else { -2 }),
            item("", "", -1),
        ];
        menu.extend(size_options(language, settings.size_percent).map(
            |(percent, label, checked)| {
                let id = format!("{}{percent}", shell::SIZE);
                (id, label, text.size.into(), i32::from(checked))
            },
        ));
        menu.extend([
            item("sound", text.sound, i32::from(settings.sound)),
            item("startup", text.start_on_login, i32::from(start_on_login)),
        ]);
        if let Some(enabled) = santa {
            menu.push(item("santa", text.santa, i32::from(enabled)));
        }
        menu.extend([item("website", text.website, -1), item("", "", -1)]);
        if multiple {
            menu.push(item("remove", text.remove, -1));
        }
        menu.push(item("quit", text.quit, -1));
        menu
    }

    impl Tray {
        pub fn new(
            language: Language,
            settings: Settings,
            start_on_login: bool,
            proxy: Proxy,
        ) -> Result<Self> {
            // Keep the menu available even if a separate tray extension goes
            // away. Explicit --windowed sessions stay independent of the Shell.
            if crate::desktop::requested()
                && let Some(shell) = shell::get()
            {
                shell.listen(proxy)?;
                shell.show_menu(panel(
                    language,
                    settings,
                    start_on_login,
                    false,
                    Status::Checking,
                    None,
                ));
                return Ok(Self::Panel(shell, language));
            }
            let icon = [24, 48]
                .into_iter()
                .map(|size| {
                    let mut data = portrait(size)?;
                    for p in data.as_chunks_mut::<4>().0 {
                        p.rotate_right(1); // RGBA to ARGB
                    }
                    let size = size as i32;
                    Ok(Icon {
                        width: size,
                        height: size,
                        data,
                    })
                })
                .collect::<Result<_>>()?;
            let item = Item {
                language,
                settings,
                start_on_login,
                santa: None,
                icon,
                multiple: false,
                status: Status::Checking,
                proxy: Mutex::new(proxy),
            };
            Ok(Self::Item(item.spawn()?))
        }

        pub fn set_state(
            &self,
            settings: Settings,
            start_on_login: bool,
            multiple: bool,
            status: Status,
            santa: Option<bool>,
        ) {
            match self {
                Self::Item(item) => {
                    item.update(|item| {
                        item.multiple = multiple;
                        item.settings = settings;
                        item.start_on_login = start_on_login;
                        item.status = status;
                        item.santa = santa;
                    });
                }
                Self::Panel(shell, language) => {
                    shell.show_menu(panel(
                        *language,
                        settings,
                        start_on_login,
                        multiple,
                        status,
                        santa,
                    ));
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_panel_follows_the_tray_menu() {
            let menu = |startup, multiple, status, santa| {
                panel(
                    Language::English,
                    Settings::default(),
                    startup,
                    multiple,
                    status,
                    santa,
                )
            };
            let state = |menu: &[shell::Entry], id: &str| {
                menu.iter().find(|entry| entry.0 == id).map(|entry| entry.3)
            };
            let one = menu(false, false, Status::Current, None);
            assert_eq!(one[0].1, format!("{PRODUCT} v{}", update::VERSION));
            assert_eq!(state(&one, "version"), Some(-2));
            assert_eq!(state(&one, "startup"), Some(0));
            assert_eq!(state(&one, "remove"), None);
            // Launching the app again is the only way to add one more.
            assert_eq!(state(&one, "add"), None);
            let several = menu(true, true, Status::Current, None);
            assert_eq!(state(&several, "startup"), Some(1));
            assert_eq!(state(&several, "remove"), Some(-1));
            for (status, expected) in [
                (Status::Checking, -2),
                (Status::Installing, -2),
                (Status::Current, -1),
                (Status::Available([1, 2, 3]), -1),
            ] {
                assert_eq!(
                    state(&menu(false, false, status, None), "update"),
                    Some(expected)
                );
            }
        }

        #[test]
        fn the_panel_shows_santa_only_on_christmas_day() {
            let menu = |santa| {
                panel(
                    Language::English,
                    Settings::default(),
                    false,
                    false,
                    Status::Current,
                    santa,
                )
            };
            let state = |menu: &[shell::Entry], id: &str| {
                menu.iter().find(|entry| entry.0 == id).map(|entry| entry.3)
            };
            assert_eq!(state(&menu(None), "santa"), None);
            assert_eq!(state(&menu(Some(true)), "santa"), Some(1));
            assert_eq!(state(&menu(Some(false)), "santa"), Some(0));
        }
    }
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
mod native {
    use super::*;
    pub struct Tray;
    impl Tray {
        pub fn new(_: Language, _: Settings, _: bool, _: Proxy) -> anyhow::Result<Self> {
            let _ = (PRODUCT, portrait);
            anyhow::bail!("No tray on this platform")
        }
        pub fn set_state(&self, _: Settings, _: bool, _: bool, _: Status, _: Option<bool>) {}
    }
}

pub use native::Tray;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_language_marks_only_the_selected_size() {
        for language in Language::ALL {
            for current in SIZES {
                let options: Vec<_> = size_options(language, current).collect();
                assert_eq!(options.len(), 4);
                for ((percent, label, checked), expected) in
                    options.into_iter().zip([50, 100, 150, 200])
                {
                    assert_eq!(percent, expected);
                    assert!(label.ends_with(&format!("({percent}%)")));
                    assert_eq!(checked, percent == current);
                }
            }
        }
    }

    #[test]
    fn update_rows_explain_the_state_and_only_enable_actions() {
        let newest = [2, 4, 6];
        for language in Language::ALL {
            let checking = update_item(language, Status::Checking);
            let current = update_item(language, Status::Current);
            let available = update_item(language, Status::Available(newest));
            let installing = update_item(language, Status::Installing);
            let check_failed = update_item(language, Status::CheckFailed);
            let install_failed = update_item(language, Status::InstallFailed);
            let manual = update_item(language, Status::Manual(newest));

            assert!(!checking.1 && !installing.1);
            assert!(current.1 && available.1 && check_failed.1 && install_failed.1 && manual.1);
            assert_ne!(checking.0, current.0);
            assert!(available.0.contains("2.4.6") && manual.0.contains("2.4.6"));
            assert_ne!(check_failed.0, install_failed.0);
        }
    }

    #[test]
    fn menu_template_keeps_the_oval_eyes_smile_and_separate_tails() {
        let (info, image) = read_rgba(MENU_TEMPLATE).unwrap();
        assert_eq!((info.width, info.height), (40, 36));
        let alpha = |x: usize, y: usize| image[(y * 40 + x) * 4 + 3];
        for (x, y) in [(2, 19), (37, 19), (20, 9), (20, 24)] {
            assert!(alpha(x, y) > 200, "{x} {y}");
        }
        for x in [14, 25] {
            assert!((19..=22).all(|y| alpha(x, y) > 200));
        }
        for (x, y) in [(0, 0), (5, 19), (34, 19), (20, 21), (20, 26)] {
            assert!(alpha(x, y) < 40, "{x} {y}");
        }
        assert!(image.chunks(4).all(|p| p[..3] == [0; 3]));
    }

    #[test]
    fn color_tray_preserves_the_mint_hair() {
        let color = portrait(32).unwrap();
        let hair = &color[(7 * 32 + 15) * 4..][..4];
        assert!(hair[1] > 180 && hair[0] < 90 && hair[3] == 255);
    }
}
