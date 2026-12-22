//! The menu bar or notification area. It is the one control that stays
//! within reach once she has no window and no Dock or taskbar icon.
use crate::strings::{Language, PRODUCT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    ToggleSound,
    Quit,
}

pub type Proxy = winit::event_loop::EventLoopProxy<Command>;

pub fn open_website() {
    use std::process::Command;

    // Some desktop launchers wait for the browser to close.
    std::thread::spawn(|| {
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

        match opener.arg("https://migu.mercen.net").status() {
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
        menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    };

    pub struct Tray {
        _icon: TrayIcon,
        sound: CheckMenuItem,
    }

    impl Tray {
        pub fn new(language: Language, sound: bool, proxy: Proxy) -> Result<Self> {
            let text = language.strings();
            let sound = CheckMenuItem::new(text.sound, true, sound, None);
            let website = MenuItem::new(text.website, true, None);
            let quit = MenuItem::new(text.quit, true, None);
            let menu = Menu::new();
            menu.append_items(&[&sound, &website, &PredefinedMenuItem::separator(), &quit])?;
            let website = website.id().clone();
            let (toggle, quit) = (sound.id().clone(), quit.id().clone());
            MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                let command = if event.id == toggle {
                    Command::ToggleSound
                } else if event.id == website {
                    return open_website();
                } else if event.id == quit {
                    Command::Quit
                } else {
                    return;
                };
                let _ = proxy.send_event(command);
            })));
            let builder = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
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
            Ok(Self { _icon: icon, sound })
        }

        pub fn set_sound(&self, on: bool) {
            self.sound.set_checked(on);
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
        menu::{CheckmarkItem, StandardItem},
    };
    use std::sync::Mutex;

    pub struct Item {
        language: Language,
        sound: bool,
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
            vec![
                CheckmarkItem {
                    label: text.sound.into(),
                    checked: self.sound,
                    activate: Box::new(|item: &mut Self| item.send(Command::ToggleSound)),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: text.website.into(),
                    activate: Box::new(|_| open_website()),
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                StandardItem {
                    label: text.quit.into(),
                    activate: Box::new(|item: &mut Self| item.send(Command::Quit)),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    pub enum Tray {
        Item(Handle<Item>),
        /// GNOME shows no tray icons by itself, so the extension has a menu.
        Panel(&'static std::sync::Arc<shell::Shell>),
    }

    impl Tray {
        pub fn new(language: Language, sound: bool, proxy: Proxy) -> Result<Self> {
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
            let commands = proxy.clone();
            let item = Item {
                language,
                sound,
                icon,
                proxy: Mutex::new(proxy),
            };
            let shell = shell::get();
            if let Some(shell) = shell {
                shell.listen(commands)?;
            }
            match (item.spawn(), shell) {
                (Ok(item), _) => Ok(Self::Item(item)),
                (Err(_), Some(shell)) => {
                    shell.show_menu(language.strings(), sound);
                    Ok(Self::Panel(shell))
                }
                (Err(e), None) => Err(e.into()),
            }
        }

        pub fn set_sound(&self, on: bool) {
            match self {
                Self::Item(item) => {
                    item.update(|item| item.sound = on);
                }
                Self::Panel(shell) => shell.set_sound(on),
            }
        }
    }
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
mod native {
    use super::*;
    pub struct Tray;
    impl Tray {
        pub fn new(_: Language, _: bool, _: Proxy) -> anyhow::Result<Self> {
            let _ = (PRODUCT, portrait);
            anyhow::bail!("No tray on this platform")
        }
        pub fn set_sound(&self, _: bool) {}
    }
}

pub use native::Tray;

#[cfg(test)]
mod tests {
    use super::*;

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
