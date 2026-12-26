use std::sync::Arc;
pub type Callback = Arc<dyn Fn(usize) + Send + Sync>;
pub const PANEL: usize = 6;
pub const CLEAR: usize = 7;
pub const QUIT: usize = 8;
pub const OFFLINE: usize = 9;
pub const ONLINE: usize = 10;
#[cfg(any(windows, target_os = "linux"))]
pub const ITEMS: [&str; 9] = [
    "截图并贴图    Ctrl+Alt+P",
    "贴剪贴板图片    Ctrl+Alt+V",
    "录制 GIF    Ctrl+Alt+G",
    "录制视频 MP4    Ctrl+Alt+R",
    "滚动长截图    Ctrl+Alt+L",
    "停止并完成    Ctrl+Alt+S",
    "文字识别与翻译",
    "关闭所有贴图",
    "退出 PinLite",
];

pub fn icon() -> Vec<u8> {
    let mut rgba = Vec::new();
    for y in 0..32i32 {
        for x in 0..32i32 {
            let d = (x - 16).abs();
            let pin = match y {
                6..=8 => d <= 6,
                9..=14 => d <= 4,
                15..=18 => d <= y - 10,
                19..=26 => d <= 1,
                _ => false,
            };
            rgba.extend(if pin {
                [255, 255, 255, 255]
            } else if (x - 16).pow(2) + (y - 16).pow(2) <= 241 {
                [12, 143, 126, 255]
            } else {
                [0; 4]
            });
        }
    }
    rgba
}
#[cfg(windows)]
pub type Host = tray_icon::TrayIcon;
#[cfg(windows)]
pub fn start(cb: Callback) -> anyhow::Result<Host> {
    use tray_icon::{
        Icon, TrayIconBuilder,
        menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    };
    let menu = Menu::new();
    for (i, name) in ITEMS.iter().enumerate() {
        if matches!(i, 2 | 6 | 8) {
            menu.append(&PredefinedMenuItem::separator())?;
        }
        menu.append(&MenuItem::with_id(i.to_string(), *name, true, None))?;
    }
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if let Ok(i) = event.id.0.parse::<usize>() {
            cb(i);
        }
    }));
    Ok(TrayIconBuilder::new()
        .with_icon(Icon::from_rgba(icon(), 32, 32)?)
        .with_tooltip("PinLite")
        .with_menu_on_left_click(true)
        .with_menu(Box::new(menu))
        .build()?)
}
#[cfg(target_os = "linux")]
pub struct Indicator(Callback);
#[cfg(target_os = "linux")]
impl ksni::Tray for Indicator {
    fn id(&self) -> String {
        "pinlite".into()
    }
    fn title(&self) -> String {
        "PinLite".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let mut data = icon();
        for px in data.chunks_exact_mut(4) {
            px.rotate_right(1);
        }
        vec![ksni::Icon {
            width: 32,
            height: 32,
            data,
        }]
    }
    fn activate(&mut self, _: i32, _: i32) {
        (self.0)(PANEL)
    }
    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        (self.0)(OFFLINE);
        true
    }
    fn watcher_online(&self) {
        (self.0)(ONLINE)
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        let mut items = vec![];
        for (i, label) in ITEMS.iter().enumerate() {
            if matches!(i, 2 | 6 | 8) {
                items.push(ksni::MenuItem::Separator);
            }
            items.push(
                ksni::menu::StandardItem {
                    label: label.to_string(),
                    activate: Box::new(move |s: &mut Self| (s.0)(i)),
                    ..Default::default()
                }
                .into(),
            );
        }
        items
    }
}
#[cfg(target_os = "linux")]
pub type Host = ksni::blocking::Handle<Indicator>;
#[cfg(target_os = "linux")]
pub fn start(cb: Callback) -> anyhow::Result<Host> {
    use ksni::blocking::TrayMethods;
    Ok(Indicator(cb).spawn()?)
}
#[cfg(target_os = "macos")]
pub type Host = ();
#[cfg(target_os = "macos")]
pub fn start(_: Callback) -> anyhow::Result<Host> {
    anyhow::bail!("Use the native macos target")
}
