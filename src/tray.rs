use std::sync::Arc;
pub type Callback = Arc<dyn Fn(usize) + Send + Sync>;
pub const PANEL: usize = 6;
pub const CLEAR: usize = 7;
pub const QUIT: usize = 8;
pub const OFFLINE: usize = 9;
pub const ONLINE: usize = 10;
pub fn entries(active: bool, missing: &str) -> Vec<(usize, String)> {
    let mut rows = Vec::new();
    for (i, (label, k)) in [
        ("截图并贴图", "P"),
        ("贴剪贴板图片", "V"),
        ("录制 GIF", "G"),
        ("录制视频 MP4", "R"),
        ("滚动长截图", "L"),
        ("停止并完成", "S"),
    ]
    .into_iter()
    .enumerate()
    {
        if i == 5 && !active {
            continue;
        }
        let suffix = if missing.contains(&format!("Key{k}")) {
            "（快捷键不可用）".to_string()
        } else {
            format!("    Ctrl+Alt+{k}")
        };
        rows.push((i, format!("{label}{suffix}")));
    }
    rows.push((CLEAR, "关闭所有贴图".into()));
    if !active {
        rows.push((QUIT, "退出 PinLite".into()));
    }
    rows
}
#[test]
fn matches_mac_menu_states() {
    for (active, keys) in [
        (false, vec![0, 1, 2, 3, 4, CLEAR, QUIT]),
        (true, vec![0, 1, 2, 3, 4, 5, CLEAR]),
    ] {
        let rows = entries(active, "KeyG ");
        assert_eq!(rows.iter().map(|x| x.0).collect::<Vec<_>>(), keys);
        assert!(rows[2].1.contains("不可用"));
    }
}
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
pub fn start(cb: Callback, missing: &str) -> anyhow::Result<Host> {
    use tray_icon::{Icon, TrayIconBuilder, menu::MenuEvent};
    let menu = windows_menu(false, missing)?;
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
pub struct Indicator(Callback, bool, String);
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
        for (i, label) in entries(self.1, &self.2) {
            if matches!(i, 2 | CLEAR) {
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
pub fn start(cb: Callback, missing: &str) -> anyhow::Result<Host> {
    use ksni::blocking::TrayMethods;
    Ok(Indicator(cb, false, missing.into()).spawn()?)
}
#[cfg(target_os = "macos")]
pub type Host = ();
#[cfg(target_os = "macos")]
pub fn start(_: Callback, _: &str) -> anyhow::Result<Host> {
    anyhow::bail!("Use the native macos target")
}

#[cfg(windows)]
fn windows_menu(active: bool, missing: &str) -> anyhow::Result<tray_icon::menu::Menu> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
    let menu = Menu::new();
    for (i, label) in entries(active, missing) {
        if matches!(i, 2 | CLEAR) {
            menu.append(&PredefinedMenuItem::separator())?;
        }
        menu.append(&MenuItem::with_id(i.to_string(), label, true, None))?;
    }
    Ok(menu)
}
pub fn set_active(host: &Host, active: bool, missing: &str) {
    #[cfg(windows)]
    if let Ok(menu) = windows_menu(active, missing) {
        host.set_menu(Some(Box::new(menu)));
    }
    #[cfg(target_os = "linux")]
    {
        let _ = host.update(|s| s.1 = active);
    }
    let _ = (host, active, missing);
}
