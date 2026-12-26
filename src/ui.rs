mod reader;
use crate::translate;
use crate::{
    capture::{self, Area, Mode, Output},
    text,
};
use crate::{save, tray};
use anyhow::{Context as _, Result, ensure};
use eframe::egui::{self, ViewportCommand as Cmd, *};
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use image::RgbaImage;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

#[cfg(windows)]
const PARKED: Pos2 = pos2(-16000., -16000.);
const TEAL: Color32 = Color32::from_rgb(90, 222, 189);
const ORANGE: Color32 = Color32::from_rgb(255, 140, 0);
const RED: Color32 = Color32::from_rgb(255, 23, 43);
const INK: Color32 = Color32::from_rgb(21, 28, 39);
const KEYS: [Code; 6] = [
    Code::KeyP,
    Code::KeyV,
    Code::KeyG,
    Code::KeyR,
    Code::KeyL,
    Code::KeyS,
];
enum Event {
    Job(Result<Output>),
    Status(String),
    Preview(RgbaImage),
    Key(usize),
}
const PIN_MENU: [(&str, &str); 7] = [
    ("复制图片", "Ctrl+C"),
    ("保存为 PNG…", "Ctrl+S"),
    ("识别文字与选字复制…", "Ctrl+T"),
    ("翻译图片文字…", ""),
    ("原始大小", "Ctrl+0"),
    ("切换半透明", ""),
    ("关闭贴图", "Ctrl+W"),
];
struct Pin {
    texture: TextureHandle,
    image: Arc<RgbaImage>,
    id: ViewportId,
    zoom: f32,
    native_alpha: bool,
    alpha: u8,
}
struct Selection {
    mode: Mode,
    origin: Option<Pos2>,
    area: Option<Rect>,
    display: xcap::Monitor,
    screen: Rect,
    backdrop: TextureHandle,
    frozen: RgbaImage,
}
enum SaveTask {
    Image(Arc<RgbaImage>),
    Recording(std::path::PathBuf),
}
struct App {
    wake: Arc<std::sync::OnceLock<Context>>,
    _tray: Option<tray::Host>,
    tray_active: bool,
    reader: reader::Reader,
    popup: Option<(ViewportId, Pos2, bool)>,
    fallback: bool,
    startup: u8,
    visible: bool,
    pending: Option<(usize, std::time::Instant)>,
    quit: bool,
    bar: Option<Rect>,
    preview_slot: Option<Rect>,
    preview_texture: Option<TextureHandle>,
    cancel: Arc<AtomicBool>,
    active_key: Arc<std::sync::atomic::AtomicUsize>,
    _manager: Option<GlobalHotKeyManager>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    pins: Vec<Pin>,
    counter: u64,
    selected: usize,
    info: String,
    words: String,
    translated: String,
    region: Option<Selection>,
    stop: Option<Arc<AtomicBool>>,
    busy: bool,
    hotkeys: String,
    border: Option<Rect>,
    live: bool,
    selection_text: String,

    saving: Option<(std::time::Instant, SaveTask)>,
}

fn fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    for path in [
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/STHeiti Light.ttc",
        "C:/Windows/Fonts/msyh.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk".into(), FontData::from_owned(bytes).into());
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts.families.get_mut(&family).unwrap().push("cjk".into());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
}
fn send(tx: &Sender<Event>, ctx: &Context, e: Event) {
    let _ = tx.send(e);
    ctx.request_repaint_of(ViewportId::ROOT);
}
fn copy(img: &RgbaImage) -> Result<String> {
    arboard::Clipboard::new()?.set_image(arboard::ImageData {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: std::borrow::Cow::Borrowed(img.as_raw()),
    })?;
    Ok("Copied image".into())
}
fn paste() -> Result<RgbaImage> {
    let v = arboard::Clipboard::new()?.get_image()?;
    RgbaImage::from_raw(v.width as _, v.height as _, v.bytes.into_owned())
        .context("No clipboard image")
}
impl App {
    fn new() -> Self {
        let wake = Arc::new(std::sync::OnceLock::<Context>::new());
        let (tx, rx) = mpsc::channel();
        let manager = GlobalHotKeyManager::new().ok();
        let mut ids = vec![];
        let mut missing = String::new();
        for (i, code) in KEYS.into_iter().enumerate() {
            let hk = HotKey::new(Some(Modifiers::ALT | Modifiers::CONTROL), code);
            if manager.as_ref().is_some_and(|m| m.register(hk).is_ok()) {
                ids.push((hk.id(), i));
            } else {
                missing.push_str(&format!("{code:?} "));
            }
        }
        let out = tx.clone();
        let context = wake.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let active_key = Arc::new(std::sync::atomic::AtomicUsize::new(usize::MAX));
        let direct = cancel.clone();
        let active = active_key.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.state() == HotKeyState::Pressed
                && let Some((_, k)) = ids.iter().find(|x| x.0 == e.id())
            {
                let stop_now = *k == 5 || active.load(Ordering::Acquire) == *k;
                if stop_now {
                    direct.store(true, Ordering::Release);
                }
                let _ = out.send(Event::Key(if stop_now { 5 } else { *k }));
                if let Some(ctx) = context.get() {
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
            }
        }));
        let out = tx.clone();
        let context = wake.clone();
        let signal = cancel.clone();
        let host = tray::start(
            Arc::new(move |k| {
                if k == 5 {
                    signal.store(true, Ordering::Release);
                }
                let _ = out.send(Event::Key(k));
                if let Some(ctx) = context.get() {
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
            }),
            &missing,
        )
        .ok();
        let fallback = host.is_none();
        Self {
            wake,
            _tray: host,
            tray_active: false,
            reader: Default::default(),
            popup: None,
            fallback,
            startup: 0,
            visible: fallback,
            pending: None,
            quit: false,
            bar: None,
            preview_slot: None,
            preview_texture: None,
            cancel,
            active_key,
            _manager: manager,
            tx,
            rx,
            pins: vec![],
            counter: 0,
            selected: 0,
            info: "选择部分文字可单独翻译".into(),
            words: String::new(),
            translated: String::new(),
            region: None,
            stop: None,
            busy: false,
            hotkeys: missing,
            border: None,
            live: false,
            selection_text: String::new(),

            saving: None,
        }
    }
    fn attach(self, ctx: &Context) -> Self {
        let _ = self.wake.set(ctx.clone());
        ctx.set_visuals(Visuals::light());
        fonts(ctx);
        ctx.style_mut(|s| {
            s.spacing.button_padding = vec2(12., 7.);
            s.spacing.item_spacing = vec2(8., 8.);
            s.visuals.selection.bg_fill = Color32::from_rgb(177, 214, 255);
            s.visuals.selection.stroke.color = Color32::BLACK;
            s.visuals.widgets.inactive.bg_fill = Color32::from_gray(238);
            s.visuals.widgets.inactive.weak_bg_fill = Color32::from_gray(238);
            s.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(217, 234, 255);
            s.visuals.window_fill = Color32::WHITE;
            s.visuals.override_text_color = Some(Color32::from_gray(28));
            s.visuals.window_corner_radius = CornerRadius::same(12);
        });
        self
    }

    // Tray and global hotkeys use hidden HWNDs on this same thread.
    // Keep their registrations and deliver the first action to the renderer.
    #[cfg(windows)]
    fn wait_for_action(&self) -> Result<bool> {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        if self.fallback {
            return Ok(true);
        }
        loop {
            while let Ok(event) = self.rx.try_recv() {
                match event {
                    Event::Key(tray::QUIT) => return Ok(false),
                    Event::Key(tray::CLEAR | 5) => continue,
                    first => {
                        self.tx
                            .send(first)
                            .map_err(|_| anyhow::anyhow!("UI queue closed"))?;
                        return Ok(true);
                    }
                }
            }
            unsafe {
                let mut msg = MSG::default();
                match GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) {
                    -1 => return Err(std::io::Error::last_os_error().into()),
                    0 => return Ok(false),
                    _ => {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
    }
    fn pin(&mut self, ctx: &Context, img: RgbaImage) {
        self.counter += 1;
        let id = ViewportId::from_hash_of(("pin", self.counter));
        let (w, h) = img.dimensions();
        let max = ctx.input(|i| i.max_texture_side) as u32;
        let thumb;
        let display = if w.max(h) > max {
            thumb = image::imageops::thumbnail(&img, max, max);
            &thumb
        } else {
            &img
        };
        let texture = ctx.load_texture(
            format!("pin{}", self.counter),
            ColorImage::from_rgba_unmultiplied(
                [display.width() as _, display.height() as _],
                display,
            ),
            TextureOptions::LINEAR,
        );
        self.selected = self.pins.len();
        self.pins.push(Pin {
            texture,
            image: Arc::new(img),
            id,
            zoom: {
                let m = ctx
                    .input(|i| i.viewport().monitor_size)
                    .unwrap_or(vec2(1280., 800.));
                (m.x * 0.8 / w as f32).min(m.y * 0.8 / h as f32).min(1.)
            },
            native_alpha: false,
            alpha: 100,
        });
        self.info = format!("Pinned · {w} × {h}");
    }
    fn panel(&mut self, ctx: &Context, visible: bool) {
        // Windows dispatches both tray and global shortcut events through
        // root redraws. Keep the root mapped, including the delayed freeze.
        if visible {
            if !self.visible || self.startup == 2 {
                self.startup = 3;
                ctx.send_viewport_cmd(Cmd::Decorations(true));
                ctx.send_viewport_cmd(Cmd::MinInnerSize(vec2(780., 330.)));
                ctx.send_viewport_cmd(Cmd::InnerSize(vec2(860., 520.)));
                #[cfg(windows)]
                {
                    ctx.send_viewport_cmd(Cmd::MousePassthrough(false));
                    let screen = ctx
                        .input(|i| i.viewport().monitor_size)
                        .unwrap_or(vec2(1024., 768.));
                    ctx.send_viewport_cmd(Cmd::OuterPosition(
                        ((screen - vec2(860., 520.)) * 0.5)
                            .max(Vec2::ZERO)
                            .to_pos2(),
                    ));
                }
            }
            ctx.send_viewport_cmd(Cmd::Visible(true));
            ctx.send_viewport_cmd(Cmd::Minimized(false));
            ctx.send_viewport_cmd(Cmd::Focus);
        } else {
            #[cfg(windows)]
            {
                ctx.send_viewport_cmd(Cmd::Minimized(false));
                ctx.send_viewport_cmd(Cmd::Decorations(false));
                ctx.send_viewport_cmd(Cmd::MinInnerSize(Vec2::splat(1.)));
                ctx.send_viewport_cmd(Cmd::InnerSize(Vec2::splat(1.)));
                ctx.send_viewport_cmd(Cmd::OuterPosition(PARKED));
                ctx.send_viewport_cmd(Cmd::MousePassthrough(true));
                ctx.send_viewport_cmd(Cmd::Visible(true));
            }
            #[cfg(not(windows))]
            ctx.send_viewport_cmd(Cmd::Visible(false));
        }
        ctx.send_viewport_cmd(Cmd::WindowLevel(if visible {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        }));
        self.visible = visible;
        ctx.request_repaint_of(ViewportId::ROOT);
    }
    fn key(&mut self, ctx: &Context, k: usize) -> Result<()> {
        match k {
            tray::PANEL => {
                self.panel(ctx, true);
                return Ok(());
            }
            tray::CLEAR => {
                self.pins.clear();
                self.selected = 0;
                return Ok(());
            }
            tray::OFFLINE | tray::ONLINE => {
                self.fallback = k == tray::OFFLINE;
                if self.fallback {
                    self.panel(ctx, true);
                }
                return Ok(());
            }
            tray::QUIT => {
                self.quit = true;
                if self.stop.is_none() {
                    ctx.send_viewport_cmd(Cmd::Close);
                    return Ok(());
                }
                return self.key(ctx, 5);
            }
            _ => {}
        }
        if k == 5 || k == self.active_key.load(Ordering::Acquire) {
            self.pending = None;
            self.region = None;
            if let Some(stop) = &self.stop {
                stop.store(true, Ordering::Release);
                self.info = "正在保存…".into();
            } else {
                self.info = "Ready".into();
            }
            return Ok(());
        }
        if self.busy {
            return Ok(());
        }
        if let Some(sel) = &self.region {
            if k == 3 && sel.mode == Mode::Video && sel.area.is_some() {
                return self.start(ctx);
            }
            return Ok(());
        }
        if k == 1 {
            self.pin(ctx, paste()?);
            return Ok(());
        }
        if self.pending.is_none() {
            self.panel(ctx, false);
            self.pending = Some((k, std::time::Instant::now() + Duration::from_millis(110)));
            ctx.request_repaint_after(Duration::from_millis(115));
        }
        Ok(())
    }
    fn freeze(&mut self, ctx: &Context, k: usize) -> Result<()> {
        let mode = match k {
            0 => Mode::Shot,
            2 => Mode::Gif,
            3 => Mode::Video,
            _ => Mode::Scroll,
        };
        let display = xcap::Monitor::all()?
            .into_iter()
            .find(|d| d.is_primary().unwrap_or(false))
            .context("Primary display not found")?;
        let scale = if cfg!(target_os = "macos") {
            1.
        } else {
            display.scale_factor()?.max(1.)
        };
        let screen = Rect::from_min_size(
            pos2(display.x()? as f32, display.y()? as f32) / scale,
            vec2(display.width()? as f32, display.height()? as f32) / scale,
        );
        let mut frozen = display
            .capture_image()
            .context("无法读取主屏，请检查屏幕采集权限")?;
        opaque_rgb(&mut frozen);
        let limit = ctx.input(|i| i.max_texture_side) as u32;
        let thumb;
        let preview = if frozen.width().max(frozen.height()) > limit {
            thumb = image::imageops::thumbnail(&frozen, limit, limit);
            &thumb
        } else {
            &frozen
        };
        let backdrop = ctx.load_texture(
            "preview",
            ColorImage::from_rgba_unmultiplied(
                [preview.width() as _, preview.height() as _],
                preview,
            ),
            TextureOptions::LINEAR,
        );
        self.region = Some(Selection {
            mode,
            origin: None,
            area: None,
            display,
            screen,
            backdrop,
            frozen,
        });
        self.info = format!("{mode:?} · drag a region or Esc");
        Ok(())
    }
    fn start(&mut self, ctx: &Context) -> Result<()> {
        let sel = self.region.take().context("No selection")?;
        let r = sel
            .area
            .context("No area")?
            .intersect(Rect::from_min_size(Pos2::ZERO, sel.screen.size()));
        ensure!(r.is_positive(), "Selection outside primary display");
        let mode = sel.mode;
        let (w, h) = sel.frozen.dimensions();
        let sx = w as f32 / sel.screen.width();
        let sy = h as f32 / sel.screen.height();
        let area = Area {
            id: sel.display.id()?,
            x: (r.left() * sx) as u32,
            y: (r.top() * sy) as u32,
            w: (r.width() * sx) as u32,
            h: (r.height() * sy) as u32,
        };
        ensure!(area.w >= 32 && area.h >= 32, "Choose a larger area");
        if mode == Mode::Shot {
            self.pin(
                ctx,
                image::imageops::crop_imm(&sel.frozen, area.x, area.y, area.w, area.h).to_image(),
            );
            return Ok(());
        }
        let absolute = r.translate(sel.screen.min.to_vec2());
        (self.bar, self.preview_slot) = controls(sel.screen, absolute, mode == Mode::Scroll);
        ensure!(
            self.bar.is_some() || !self.hotkeys.contains("KeyS") || !self.fallback,
            "请留出停止按钮空间"
        );
        self.cancel.store(false, Ordering::Release);
        self.active_key.store(
            match mode {
                Mode::Video => 3,
                Mode::Gif => 2,
                _ => 4,
            },
            Ordering::Release,
        );
        self.border = Some(absolute);
        self.live = false;
        self.busy = true;
        self.info = "Starting…".into();
        let stop = self.cancel.clone();
        self.stop = Some(stop.clone());
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                capture::run(
                    area,
                    mode,
                    stop,
                    |s| send(&tx, &ctx, Event::Status(s)),
                    |im| send(&tx, &ctx, Event::Preview(im)),
                )
            }))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Capture worker failed")));
            send(&tx, &ctx, Event::Job(res));
        });
        Ok(())
    }
    fn selector(&mut self, ctx: &Context) {
        let Some(sel) = self.region.as_mut() else {
            return;
        };
        if let Some(r) = sel.area {
            let abs = r.translate(sel.screen.min.to_vec2());
            outline(ctx, abs, ORANGE);
            let mut start = false;
            let mut cancel = false;
            let pos = pos2(
                (abs.center().x - 120.).clamp(sel.screen.left(), sel.screen.right() - 240.),
                if abs.bottom() + 58. < sel.screen.bottom() {
                    abs.bottom() + 6.
                } else {
                    (abs.top() - 54.).max(sel.screen.top())
                },
            );
            toolbar(ctx, pos, vec2(240., 50.), |ui| {
                start = ui
                    .add(
                        Button::new(RichText::new("开始录制    Ctrl+Alt+R").color(Color32::BLACK))
                            .fill(ORANGE),
                    )
                    .clicked();
                cancel = ui.button("取消").clicked()
                    || ui.input(|i| i.key_pressed(Key::Escape) || i.viewport().close_requested());
            });
            if cancel {
                self.region = None;
            } else if start && let Err(e) = self.start(ctx) {
                self.panel(ctx, true);
                self.reader.error = true;
                self.info = e.to_string();
            }
            return;
        }
        let mut cancel = false;
        let mut start = false;
        let builder = ViewportBuilder::default()
            .with_title("PinLite selection")
            .with_position(sel.screen.min)
            .with_inner_size(sel.screen.size())
            .with_decorations(false)
            .with_always_on_top()
            .with_transparent(false)
            .with_taskbar(false)
            .with_resizable(false);
        ctx.show_viewport_immediate(ViewportId::from_hash_of("selection"), builder, |c, _| {
            cancel = c.input(|i| {
                i.key_pressed(Key::Escape)
                    || i.pointer.secondary_clicked()
                    || i.viewport().close_requested()
            });
            let bounds = c.screen_rect();
            let p = c.layer_painter(LayerId::background());
            p.image(
                sel.backdrop.id(),
                bounds,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            let factor = sel.screen.size() / bounds.size();
            {
                c.set_cursor_icon(CursorIcon::Crosshair);
                c.input(|i| {
                    if i.pointer.primary_pressed() {
                        sel.origin = i.pointer.interact_pos()
                    }
                    if let (Some(a), Some(b)) = (sel.origin, i.pointer.interact_pos()) {
                        let r = Rect::from_two_pos(a, b).intersect(bounds);
                        if i.pointer.primary_released() {
                            if r.width() >= 32. && r.height() >= 32. {
                                sel.area = Some(Rect::from_min_max(
                                    (r.min.to_vec2() * factor).to_pos2(),
                                    (r.max.to_vec2() * factor).to_pos2(),
                                ));
                                start = sel.mode != Mode::Video;
                            } else {
                                sel.origin = None
                            }
                        }
                    }
                });
            }
            let r = (|| {
                sel.origin
                    .zip(c.pointer_latest_pos())
                    .map(|(a, b)| Rect::from_two_pos(a, b).intersect(bounds))
            })();
            // No full-screen dimming. The two outlines stay outside the crop.
            if let Some(r) = r {
                p.rect_stroke(
                    r.expand(2.),
                    0.,
                    Stroke::new(1_f32, INK),
                    StrokeKind::Outside,
                );
                p.rect_stroke(r, 0., Stroke::new(2_f32, TEAL), StrokeKind::Outside);
            }
            if let Some(r) = r {
                let label = format!(
                    "{} × {}",
                    (r.width() / bounds.width() * sel.frozen.width() as f32) as u32,
                    (r.height() / bounds.height() * sel.frozen.height() as f32) as u32
                );
                let at = pos2(r.left().min(bounds.right() - 136.), (r.top() - 34.).max(4.));
                let tag = Rect::from_min_size(at, vec2(132., 27.));
                p.rect_filled(tag, 6., INK);
                p.text(
                    tag.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::monospace(13.),
                    TEAL,
                );
                for pos in [
                    r.left_top(),
                    r.right_top(),
                    r.left_bottom(),
                    r.right_bottom(),
                ] {
                    p.circle_filled(pos, 3., Color32::WHITE);
                }
            } else {
                let hint = match sel.mode {
                    Mode::Shot => "截图并贴图",
                    Mode::Video => "MP4   框选后手动开始",
                    Mode::Gif => "GIF   松开立即录制",
                    Mode::Scroll => "长截图   选择滚动区域",
                };
                let tag =
                    Rect::from_center_size(bounds.center_top() + vec2(0., 52.), vec2(330., 40.));
                p.rect_filled(tag, 12., INK);
                p.text(
                    tag.center(),
                    Align2::CENTER_CENTER,
                    format!("{hint}     ·     Esc 取消"),
                    FontId::proportional(15.),
                    Color32::WHITE,
                );
            }
        });
        if cancel || start || sel.area.is_some() {
            ctx.request_repaint();
        }
        if cancel {
            self.region = None;
            self.info = "Cancelled".into()
        } else if start && let Err(e) = self.start(ctx) {
            self.panel(ctx, true);
            self.reader.error = true;
            self.info = e.to_string();
        }
    }
    fn action(&mut self, ctx: &Context, act: usize) {
        let img = self.pins.get(self.selected).map(|p| p.image.clone());
        if matches!(act, 2 | 6) {
            if self.busy {
                return;
            }
            let Some(pin) = self.pins.get(self.selected) else {
                return;
            };
            self.reader = reader::Reader::new(pin, act == 6);
            self.words.clear();
            self.selection_text.clear();
            self.translated.clear();

            self.panel(ctx, true);
        }
        let act = if act == 6 { 2 } else { act };
        if act <= 1 {
            let Some(img) = img else { return };
            self.reader.error = false;
            if act == 1 {
                self.defer_save(ctx, SaveTask::Image(img));
                return;
            }
            self.info = copy(&img).unwrap_or_else(|e| {
                self.reader.error = true;
                self.panel(ctx, true);
                e.to_string()
            });
            return;
        }
        if self.busy {
            return;
        }
        let s = if self.selection_text.is_empty() {
            self.words.clone()
        } else {
            self.selection_text.clone()
        };
        self.busy = true;
        self.reader.error = false;
        self.translated.clear();
        self.info = if act == 2 {
            "正在本地识别…"
        } else {
            "翻译中…"
        }
        .into();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let r = std::panic::catch_unwind(|| {
                if act == 2 {
                    text::regions((*img.context("Choose a pin")?).clone()).map(Output::Words)
                } else {
                    translate::run(&s).map(Output::Translation)
                }
            })
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Text worker failed")));
            send(&tx, &ctx, Event::Job(r));
        });
    }
    fn defer_save(&mut self, ctx: &Context, task: SaveTask) {
        self.saving = Some((std::time::Instant::now() + Duration::from_millis(100), task));
        ctx.request_repaint();
    }
    fn pins(&mut self, ctx: &Context) {
        let mut choice = None;
        #[cfg(windows)]
        if let Some((id, _, false)) = self.popup
            && let Ok(command) = native_pin_menu(id)
        {
            self.popup = None;
            choice = command.map(|index| (id, index));
        }
        if let Some((id, position, seen)) = self.popup {
            if self.pins.iter().any(|p| p.id == id) {
                let mut dismiss = false;
                let mut focused = false;
                let builder = ViewportBuilder::default()
                    .with_position(position)
                    .with_inner_size(vec2(248., 222.))
                    .with_taskbar(false)
                    .with_always_on_top()
                    .with_decorations(false)
                    .with_resizable(false);
                ctx.show_viewport_immediate(
                    ViewportId::from_hash_of(("pin-menu", id)),
                    builder,
                    |c, _| {
                        focused = c.input(|i| i.focused);
                        dismiss = (seen && !focused)
                            || c.input(|i| {
                                i.key_pressed(Key::Escape) || i.viewport().close_requested()
                            });
                        CentralPanel::default()
                            .frame(Frame::new().fill(Color32::from_gray(248)).inner_margin(6))
                            .show(c, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.;
                                for (index, (label, key)) in PIN_MENU.iter().enumerate() {
                                    let (rect, r) =
                                        ui.allocate_exact_size(vec2(236., 30.), Sense::click());
                                    let color = if r.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            5.,
                                            Color32::from_rgb(0, 118, 235),
                                        );
                                        Color32::WHITE
                                    } else {
                                        Color32::from_gray(28)
                                    };
                                    ui.painter().text(
                                        rect.left_center() + vec2(10., 0.),
                                        Align2::LEFT_CENTER,
                                        *label,
                                        FontId::proportional(14.),
                                        color,
                                    );
                                    ui.painter().text(
                                        rect.right_center() - vec2(10., 0.),
                                        Align2::RIGHT_CENTER,
                                        *key,
                                        FontId::proportional(13.),
                                        color,
                                    );
                                    if r.clicked() {
                                        choice = Some((id, index));
                                        dismiss = true;
                                    }
                                }
                            });
                    },
                );
                self.popup = if dismiss {
                    ctx.request_repaint();
                    None
                } else {
                    Some((id, position, seen || focused))
                };
            } else {
                self.popup = None;
            }
        }
        let mut close = None;
        let mut action = None;
        for (i, pin) in self.pins.iter_mut().enumerate() {
            let base = vec2(pin.image.width() as f32, pin.image.height() as f32);

            let original_zoom = pin.zoom;
            let build = ViewportBuilder::default()
                .with_title(format!("PinLite-{}-{:?}", std::process::id(), pin.id))
                .with_taskbar(false)
                .with_decorations(false)
                .with_inner_size((base * pin.zoom).max(vec2(32., 32.)))
                .with_window_level(if self.saving.is_some() {
                    WindowLevel::AlwaysOnBottom
                } else if self.visible {
                    WindowLevel::Normal
                } else {
                    WindowLevel::AlwaysOnTop
                })
                .with_transparent(true);
            ctx.show_viewport_immediate(pin.id, build, |c, _| {
                if c.input(|input| {
                    input.viewport().close_requested() || input.key_pressed(Key::Escape)
                }) {
                    close = Some(i)
                }
                let rect = c.screen_rect();
                c.layer_painter(LayerId::background()).image(
                    pin.texture.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    if pin.native_alpha {
                        Color32::WHITE
                    } else {
                        Color32::from_white_alpha((pin.alpha as f32 * 2.55).round() as u8)
                    },
                );
                CentralPanel::default().frame(Frame::NONE).show(c, |ui| {
                    let r = ui.interact(rect, Id::new("pin"), Sense::click_and_drag());
                    if r.drag_started() {
                        c.send_viewport_cmd(Cmd::StartDrag);
                    }
                    if r.clicked() || r.secondary_clicked() || r.drag_started() {
                        self.selected = i;
                    }
                    if r.double_clicked() {
                        close = Some(i);
                    }
                    for (a, k) in [Key::C, Key::S, Key::T].into_iter().enumerate() {
                        if c.input(|i| i.modifiers.ctrl && !i.modifiers.alt && i.key_pressed(k)) {
                            action = Some((i, a));
                        }
                    }
                    let old_alpha = pin.alpha;
                    let scroll = c.input(|v| v.raw_scroll_delta.y);
                    if scroll != 0. && c.input(|i| i.modifiers.ctrl) {
                        pin.alpha = (pin.alpha as i32 + if scroll > 0. { 5 } else { -5 })
                            .clamp(15, 100) as u8;
                    } else if scroll != 0. {
                        pin.zoom = (pin.zoom * (scroll * 0.005).exp()).clamp(0.1, 6.);
                    }
                    if r.secondary_clicked()
                        && let Some(p) = r.interact_pointer_pos()
                    {
                        let (origin, screen) = c.input(|i| {
                            (
                                i.viewport().inner_rect.map_or(Pos2::ZERO, |r| r.min),
                                i.viewport().monitor_size,
                            )
                        });
                        let mut pos = origin + p.to_vec2();
                        if let Some(size) = screen
                            && origin.x >= 0.
                            && origin.y >= 0.
                            && origin.x < size.x
                            && origin.y < size.y
                        {
                            pos = pos.min((size - vec2(250., 224.)).to_pos2());
                        }
                        self.popup = Some((pin.id, pos, false));
                        ctx.request_repaint();
                    }
                    let command = choice
                        .filter(|(id, _)| *id == pin.id)
                        .map(|(_, a)| a)
                        .or_else(|| {
                            c.input(|i| {
                                if i.modifiers.ctrl && !i.modifiers.alt {
                                    if i.key_pressed(Key::Num0) {
                                        return Some(4);
                                    }
                                    if i.key_pressed(Key::W) {
                                        return Some(6);
                                    }
                                }
                                None
                            })
                        });
                    match command {
                        Some(a @ 0..=2) => action = Some((i, a)),
                        Some(3) => action = Some((i, 6)),
                        Some(4) => pin.zoom = 1.,
                        Some(5) => pin.alpha = if pin.alpha == 100 { 55 } else { 100 },
                        Some(6) => close = Some(i),
                        _ => {}
                    }
                    if original_zoom != pin.zoom {
                        let size = (base * pin.zoom).max(vec2(32., 32.));
                        if let Some(frame) = c.input(|i| i.viewport().inner_rect) {
                            c.send_viewport_cmd(Cmd::OuterPosition(frame.center() - size * 0.5));
                        }
                        c.send_viewport_cmd(Cmd::InnerSize(size));
                    }
                    if pin.alpha != old_alpha {
                        #[cfg(windows)]
                        {
                            pin.native_alpha = window_alpha(pin.id, pin.alpha);
                        }
                        c.request_repaint();
                    }
                });
            });
        }
        if let Some((i, a)) = action {
            self.selected = i;
            self.action(ctx, a)
        }
        if let Some(i) = close {
            self.pins.remove(i);
            self.selected = self.selected.min(self.pins.len().saturating_sub(1));
        }
    }
}
fn edges(r: Rect) -> [Rect; 4] {
    let outer = r.expand(3.);
    [
        Rect::from_min_max(outer.min, pos2(outer.right(), r.top())),
        Rect::from_min_max(pos2(outer.left(), r.bottom()), outer.max),
        Rect::from_min_max(pos2(outer.left(), r.top()), r.left_bottom()),
        Rect::from_min_max(r.right_top(), pos2(outer.right(), r.bottom())),
    ]
}
fn outline(ctx: &Context, r: Rect, color: Color32) {
    for (i, edge) in edges(r).into_iter().enumerate() {
        let b = ViewportBuilder::default()
            .with_position(edge.min)
            .with_inner_size(edge.size())
            .with_taskbar(false)
            .with_always_on_top()
            .with_decorations(false)
            .with_active(false)
            .with_resizable(false)
            .with_mouse_passthrough(true);
        ctx.show_viewport_immediate(ViewportId::from_hash_of(("edge", i)), b, |c, _| {
            c.layer_painter(LayerId::background())
                .rect_filled(c.screen_rect(), 0., color);
        });
    }
}
fn toolbar(ctx: &Context, pos: Pos2, size: Vec2, mut draw: impl FnMut(&mut Ui)) {
    let b = ViewportBuilder::default()
        .with_position(pos)
        .with_inner_size(size)
        .with_taskbar(false)
        .with_always_on_top()
        .with_decorations(false)
        .with_resizable(false);
    ctx.show_viewport_immediate(ViewportId::from_hash_of("bar"), b, |c, _| {
        CentralPanel::default()
            .frame(Frame::new().fill(Color32::from_gray(246)).inner_margin(8))
            .show(c, |ui| {
                ui.horizontal(|ui| draw(ui));
            });
    });
}
#[test]
fn outline_never_covers_content() {
    let r = Rect::from_min_size(pos2(240., 175.), vec2(383., 192.));
    for edge in edges(r) {
        assert!(!edge.intersect(r).is_positive());
    }
}
impl eframe::App for App {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if self.startup == 0 {
            self.startup = 1;
            ctx.request_repaint();
        } else if self.startup == 1 {
            self.startup = 2;
            self.panel(ctx, self.visible);
        }
        if let Some((key, when)) = self.pending {
            if let Some(wait) = when.checked_duration_since(std::time::Instant::now()) {
                ctx.request_repaint_after(wait);
            } else {
                self.pending = None;
                if let Err(e) = self.freeze(ctx, key) {
                    self.reader.error = true;
                    self.info = format!("{e:#}");
                    self.panel(ctx, true);
                }
            }
        }
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Event::Key(k) => {
                    if let Err(e) = self.key(ctx, k) {
                        self.panel(ctx, true);
                        self.reader.error = true;
                        self.info = e.to_string()
                    }
                }
                Event::Preview(im) => {
                    self.preview_texture = Some(ctx.load_texture(
                        "stitched-preview",
                        ColorImage::from_rgba_unmultiplied(
                            [im.width() as _, im.height() as _],
                            &im,
                        ),
                        TextureOptions::LINEAR,
                    ));
                }
                Event::Status(s) => {
                    self.live = true;
                    self.info = s;
                }
                Event::Job(res) => {
                    self.busy = false;
                    if self.stop.take().is_some() {
                        self.border = None;
                        self.live = false;
                        self.bar = None;
                        self.preview_slot = None;
                        self.preview_texture = None;
                        self.active_key.store(usize::MAX, Ordering::Release);
                    }
                    match res {
                        Ok(Output::Image(img)) => self.pin(ctx, img),
                        Ok(Output::Saved(p)) => {
                            self.defer_save(ctx, SaveTask::Recording(p));
                        }
                        Ok(Output::Words(t)) => {
                            ctx.request_repaint();
                            self.words = t
                                .iter()
                                .map(|line| line.text.as_str())
                                .collect::<Vec<_>>()
                                .join("\n");
                            self.reader.lines = t;
                            self.translated.clear();
                            self.selection_text.clear();
                            self.info = "未选中时使用全文".into();
                            if self.reader.auto && !self.words.is_empty() && self.visible {
                                self.reader.translation_open = true;
                                self.action(ctx, 3);
                            }
                        }
                        Ok(Output::Translation(t)) => {
                            ctx.request_repaint();
                            self.translated = t;
                            self.info = "翻译完成".into();
                        }
                        Err(e) => {
                            self.reader.error = true;
                            self.info = format!("{e:#}");
                            self.panel(ctx, true);
                        }
                    }
                }
            }
        }
        if let Some((at, _)) = &self.saving {
            ctx.send_viewport_cmd(Cmd::WindowLevel(WindowLevel::Normal));
            if let Some(wait) = at.checked_duration_since(std::time::Instant::now()) {
                ctx.request_repaint_after(wait);
            } else {
                let (_, task) = self.saving.take().unwrap();
                let result = match task {
                    SaveTask::Image(im) => save::image(&im),
                    SaveTask::Recording(path) => save::recording(&path),
                };
                self.reader.error = result.is_err();
                self.info = result.unwrap_or_else(|e| format!("{e:#}"));
                if self.visible || self.reader.error || self.info.starts_with("未另存") {
                    self.panel(ctx, true);
                }
                ctx.request_repaint();
            }
        }
        if self.quit && self.stop.is_none() && self.saving.is_none() {
            ctx.send_viewport_cmd(Cmd::Close);
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if !self.fallback || self.stop.is_some() {
                ctx.send_viewport_cmd(Cmd::CancelClose);
                self.reader = Default::default();
                self.words = String::new();
                self.selection_text = String::new();
                self.translated = String::new();
                self.panel(ctx, false);
            }
            if self.fallback {
                let _ = self.key(ctx, tray::QUIT);
            }
        }
        self.selector(ctx);
        self.pins(ctx);
        let active =
            self.stop.is_some() || self.region.as_ref().is_some_and(|s| s.mode != Mode::Shot);
        if active != self.tray_active {
            self.tray_active = active;
            if let Some(host) = &self._tray {
                tray::set_active(host, active, &self.hotkeys);
            }
        }
        if let Some(rect) = self.border {
            outline(ctx, rect, if self.live { RED } else { ORANGE });
            if let (Some(slot), Some(texture)) = (self.preview_slot, &self.preview_texture) {
                let b = ViewportBuilder::default()
                    .with_title("长截图预览")
                    .with_inner_size(slot.size())
                    .with_position(slot.min)
                    .with_decorations(false)
                    .with_always_on_top()
                    .with_taskbar(false)
                    .with_active(false)
                    .with_mouse_passthrough(true)
                    .with_resizable(false);
                ctx.show_viewport_immediate(
                    ViewportId::from_hash_of("stitch-preview"),
                    b,
                    |c, _| {
                        let p = c.layer_painter(LayerId::background());
                        let screen = c.screen_rect();
                        p.rect_filled(screen, 0., INK);
                        let s = texture.size_vec2();
                        let fit = ((screen.width() - 8.) / s.x).min((screen.height() - 8.) / s.y);
                        p.image(
                            texture.id(),
                            Rect::from_center_size(screen.center(), s * fit),
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            Color32::WHITE,
                        );
                    },
                );
            }
            ctx.request_repaint_after(Duration::from_millis(200));
            if let Some(bar) = self.bar {
                let mut stop = false;
                toolbar(ctx, bar.min, bar.size(), |ui| {
                    let label = if bar.width() >= 204. {
                        "停止   Ctrl+Alt+S"
                    } else {
                        "停止"
                    };
                    stop = ui
                        .add(Button::new(RichText::new(label).color(Color32::WHITE)).fill(RED))
                        .clicked()
                        || ui.input(|i| i.viewport().close_requested());
                    if bar.width() >= 204. {
                        ui.label(&self.info);
                    }
                });
                if stop {
                    let _ = self.key(ctx, 5);
                }
            }
        }
        if self.fallback
            && !self.visible
            && self.pending.is_none()
            && self.region.is_none()
            && self.stop.is_none()
        {
            self.panel(ctx, true);
        }
        if !self.visible {
            return;
        }
        self.reader_ui(ctx);
    }
}
pub fn run() -> Result<()> {
    #[cfg(windows)]
    let app = App::new();
    #[cfg(windows)]
    if !app.wait_for_action()? {
        return Ok(());
    }
    let viewport = ViewportBuilder::default();
    #[cfg(windows)]
    let viewport = viewport.with_position(PARKED);
    let opts = eframe::NativeOptions {
        viewport: viewport
            .with_title("文字识别   ·   在图片或右侧文字中拖选")
            .with_inner_size(vec2(1., 1.))
            .with_decorations(false)
            .with_visible(cfg!(windows))
            .with_active(false)
            .with_taskbar(false)
            .with_icon(IconData {
                rgba: tray::icon(),
                width: 32,
                height: 32,
            }),
        ..Default::default()
    };
    eframe::run_native(
        "PinLite",
        opts,
        Box::new(move |cc| {
            #[cfg(not(windows))]
            let app = App::new();
            Ok(Box::new(app.attach(&cc.egui_ctx)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

#[cfg(windows)]
fn pin_hwnd(id: ViewportId) -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let title: Vec<u16> = format!("PinLite-{}-{:?}", std::process::id(), id)
        .encode_utf16()
        .chain([0])
        .collect();
    // Only touch the uniquely named pin owned by this process.
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        let mut owner = 0;
        if hwnd.is_null()
            || GetWindowThreadProcessId(hwnd, &mut owner) == 0
            || owner != std::process::id()
        {
            return None;
        }
        Some(hwnd)
    }
}

// A dismissed menu is successful. Only setup errors need the viewport fallback.
#[cfg(windows)]
fn native_pin_menu(id: ViewportId) -> Result<Option<usize>, ()> {
    use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::*};
    let hwnd = pin_hwnd(id).ok_or(())?;
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) == 0 {
            return Err(());
        }
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return Err(());
        }
        for (i, &(label, key)) in PIN_MENU.iter().enumerate() {
            let title: Vec<u16> = format!("{label}\t{key}")
                .encode_utf16()
                .chain([0])
                .collect();
            if AppendMenuW(menu, MF_STRING, i + 1, title.as_ptr()) == 0 {
                DestroyMenu(menu);
                return Err(());
            }
        }
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        Ok((cmd as usize)
            .checked_sub(1)
            .filter(|&i| i < PIN_MENU.len()))
    }
}

#[cfg(windows)]
fn window_alpha(id: ViewportId, alpha: u8) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let Some(hwnd) = pin_hwnd(id) else {
        return false;
    };
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        SetWindowLongW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED as i32);
        SetLayeredWindowAttributes(hwnd, 0, (alpha as f32 * 2.55).round() as u8, LWA_ALPHA) != 0
    }
}

fn opaque_rgb(frame: &mut RgbaImage) {
    for pixel in frame.pixels_mut() {
        pixel[3] = 255;
    }
}
#[test]
fn preview_and_png_preserve_rgb() {
    let mut frame = RgbaImage::from_fn(80, 80, |x, y| {
        image::Rgba([x as u8 * 3, y as u8 * 3, 255, 0])
    });
    opaque_rgb(&mut frame);
    let crop = image::imageops::crop_imm(&frame, 5, 7, 60, 50).to_image();
    let mut bytes = std::io::Cursor::new(Vec::new());
    crop.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let decoded = image::load_from_memory(bytes.get_ref()).unwrap().to_rgba8();
    for (x, y, p) in decoded.enumerate_pixels() {
        assert_eq!(p.0, [(x + 5) as u8 * 3, (y + 7) as u8 * 3, 255, 255]);
    }
}

fn controls(screen: Rect, area: Rect, scroll: bool) -> (Option<Rect>, Option<Rect>) {
    let left = area.left() - screen.left();
    let right = screen.right() - area.right();
    let room = left.max(right) - 12.;
    let width = room.min(192.);
    let x = if right >= left {
        area.right() + 6.
    } else {
        area.left() - width - 6.
    };
    let top = area.top().min(screen.bottom() - 60.);
    if room >= 80. && scroll {
        let h = (screen.height() - 68.).min(408.);
        let y = top.min(screen.bottom() - h - 58.);
        return (
            Some(Rect::from_min_size(pos2(x, y + h + 4.), vec2(width, 50.))),
            Some(Rect::from_min_size(pos2(x, y), vec2(width, h))),
        );
    }
    let w = screen.width().min(280.);
    let xbar = area.left().min(screen.right() - w);
    let y = if screen.bottom() - area.bottom() >= 58. {
        Some(area.bottom() + 6.)
    } else if area.top() - screen.top() >= 58. {
        Some(area.top() - 56.)
    } else {
        None
    };
    if let Some(y) = y {
        let bar = Rect::from_min_size(pos2(xbar, y), vec2(w, 50.));
        let free = (area.top() - screen.top()).max(screen.bottom() - area.bottom());
        let preview = if scroll && free >= 150. {
            let h = (free - 68.).min(320.);
            let y = if area.top() - screen.top() >= screen.bottom() - area.bottom() {
                screen.top() + 4.
            } else {
                screen.bottom() - h - 4.
            };
            Some(Rect::from_min_size(pos2(xbar, y), vec2(w, h)))
        } else {
            None
        };
        return (Some(bar), preview);
    }
    if room >= 80. {
        return (
            Some(Rect::from_min_size(pos2(x, top), vec2(width, 50.))),
            None,
        );
    }
    (None, None)
}
#[test]
fn side_preview_stays_outside_capture() {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.));
    for x in [10., 700.] {
        let r = Rect::from_min_size(pos2(x, 250.), vec2(550., 500.));
        let (bar, pic) = controls(screen, r, true);
        for control in [bar.unwrap(), pic.unwrap()] {
            assert!(screen.contains_rect(control) && !control.intersects(r));
        }
        assert!(!bar.unwrap().intersects(pic.unwrap()));
    }
}
