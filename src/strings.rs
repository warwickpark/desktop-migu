//! Everything the app says in writing. The product is Desktop Migu in every
//! language, while the pet goes by the name people use for her locally.
//! Run tools/fonts.py after changing tutorial text. Menus use system fonts.
pub const PRODUCT: &str = "Desktop Migu";
/// How operating systems tell the app apart. Keep it equal to the bundle
/// identifier in tools/package.sh.
pub const APP_ID: &str = "net.mercen.migu";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Korean,
    English,
    Japanese,
    Chinese,
}

pub struct Strings {
    /// One title and instruction for each step of the tutorial, in order.
    pub steps: [(&'static str, &'static str); 5],
    pub sound: &'static str,
    pub size: &'static str,
    pub settings: &'static str,
    pub sizes: [&'static str; 4],
    pub start_on_login: &'static str,
    pub website: &'static str,
    pub quit: &'static str,
}

impl Language {
    #[cfg(test)]
    pub const ALL: [Self; 4] = [Self::Korean, Self::English, Self::Japanese, Self::Chinese];

    pub fn system() -> Self {
        Self::from_locale(&sys_locale::get_locale().unwrap_or_default())
    }

    fn from_locale(locale: &str) -> Self {
        let language = locale.split(['-', '_', '.']).next().unwrap_or_default();
        match language.to_ascii_lowercase().as_str() {
            "ko" => Self::Korean,
            "ja" => Self::Japanese,
            "zh" => Self::Chinese,
            _ => Self::English,
        }
    }

    pub fn strings(self) -> &'static Strings {
        match self {
            Self::Korean => &Strings {
                steps: [
                    ("불러보기", "마우스를 좌우로 빠르게 흔들어 보세요."),
                    ("매달리기", "밐빵이가 폴짝 뛰어 매달려요."),
                    ("그네 태우기", "매달린 밐빵이를 좌우로 살살 흔들어 주세요."),
                    (
                        "쓰다듬기",
                        "머리에 마우스를 올리고 좌우로 살살 쓰다듬어 주세요.",
                    ),
                    ("들어 올리기", "밐빵이를 들어주세요."),
                ],
                sound: "효과음",
                size: "크기",
                settings: "설정",
                sizes: ["작게", "기본", "크게", "아주 크게"],
                start_on_login: "컴퓨터 시작 시 자동 실행",
                website: "공식 홈페이지",
                quit: "밐빵이 종료",
            },
            Self::English => &Strings {
                steps: [
                    ("Call Migu", "Shake your mouse quickly from side to side."),
                    ("Hang on", "Migu hops up and grabs your cursor."),
                    ("Swing", "Gently swing Migu from side to side."),
                    (
                        "Head pats",
                        "Rest your cursor on Migu’s head and stroke gently from side to side.",
                    ),
                    ("Pick up", "Pick Migu up."),
                ],
                sound: "Sound effects",
                size: "Size",
                settings: "Settings",
                sizes: ["Small", "Normal", "Large", "Huge"],
                start_on_login: "Start on login",
                website: "Official Website",
                quit: "Quit Migu",
            },
            Self::Japanese => &Strings {
                steps: [
                    ("呼んでみる", "マウスを左右にすばやく振ってみてください。"),
                    ("つかまる", "ふわがぴょんと跳んでつかまります。"),
                    (
                        "ブランコ",
                        "つかまったふわを左右にやさしく揺らしてください。",
                    ),
                    (
                        "なでなで",
                        "頭にマウスをのせて、左右にやさしくなでてください。",
                    ),
                    ("持ち上げる", "ふわを持ち上げてください。"),
                ],
                sound: "効果音",
                size: "大きさ",
                settings: "設定",
                sizes: ["小さめ", "標準", "大きめ", "特大"],
                start_on_login: "ログイン時に自動起動",
                website: "公式サイト",
                quit: "ふわを終了",
            },
            Self::Chinese => &Strings {
                steps: [
                    ("叫过来", "左右快速晃动鼠标试试。"),
                    ("挂上来", "Fufu 会轻轻一跳，抓住鼠标。"),
                    ("荡秋千", "左右轻轻晃动挂着的 Fufu。"),
                    ("摸摸头", "把鼠标放在头上，左右轻轻抚摸。"),
                    ("抱起来", "把 Fufu 拎起来吧。"),
                ],
                sound: "音效",
                size: "大小",
                settings: "设置",
                sizes: ["小", "默认", "大", "特大"],
                start_on_login: "登录时自动启动",
                website: "官方网站",
                quit: "退出 Fufu",
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_locale_selects_her_local_name() {
        for (locale, language, name) in [
            ("ko-KR", Language::Korean, "밐빵이"),
            ("ko_KR.UTF-8", Language::Korean, "밐빵이"),
            ("ja", Language::Japanese, "ふわ"),
            ("zh-Hans-CN", Language::Chinese, "Fufu"),
            ("zh-TW", Language::Chinese, "Fufu"),
            ("en-US", Language::English, "Migu"),
            ("fr-FR", Language::English, "Migu"),
            ("", Language::English, "Migu"),
        ] {
            assert_eq!(Language::from_locale(locale), language, "{locale}");
            let text = language.strings();
            assert!(text.quit.contains(name));
            assert!(text.steps[1].1.contains(name) && text.steps[4].1.contains(name));
        }
    }
}
