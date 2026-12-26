use crate::translate::{self, Mode as Translation};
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
    Key(usize),
}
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
struct App {
    _tray: Option<tray::Host>,
    fallback: bool,
    startup: u8,
    visible: bool,
    pending: Option<(usize, std::time::Instant)>,
    quit: bool,
    bar: Option<Pos2>,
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

    translation: Translation,
    confirm: Option<String>,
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
    fn new(ctx: &Context) -> Self {
        ctx.set_visuals(Visuals::dark());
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
        let context = ctx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.state() == HotKeyState::Pressed
                && let Some((_, k)) = ids.iter().find(|x| x.0 == e.id())
            {
                send(&out, &context, Event::Key(*k));
            }
        }));
        let out = tx.clone();
        let context = ctx.clone();
        let host = tray::start(Arc::new(move |k| send(&out, &context, Event::Key(k)))).ok();
        let fallback = host.is_none();
        fonts(ctx);
        ctx.style_mut(|s| {
            s.spacing.button_padding = vec2(12., 7.);
            s.spacing.item_spacing = vec2(8., 8.);
            s.visuals.selection.bg_fill = Color32::from_rgb(17, 107, 99);
            s.visuals.widgets.inactive.bg_fill = Color32::from_rgb(41, 53, 69);
            s.visuals.widgets.hovered.bg_fill = Color32::from_rgb(44, 88, 89);
            s.visuals.extreme_bg_color = Color32::from_rgb(14, 20, 30);
            s.visuals.window_corner_radius = CornerRadius::same(12);
        });
        Self {
            _tray: host,
            fallback,
            startup: 0,
            visible: fallback,
            pending: None,
            quit: false,
            bar: None,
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

            translation: Translation::Offline,
            confirm: None,
        }
    }
    fn pin(&mut self, ctx: &Context, img: RgbaImage) {
        self.counter += 1;
        let id = ViewportId::from_hash_of(("pin", self.counter));
        let (w, h) = img.dimensions();
        let max = ctx.input(|i| i.max_texture_side) as u32;
        let display = if w.max(h) > max {
            image::imageops::thumbnail(&img, max, max)
        } else {
            img.clone()
        };
        let texture = ctx.load_texture(
            format!("pin{}", self.counter),
            ColorImage::from_rgba_unmultiplied(
                [display.width() as _, display.height() as _],
                &display,
            ),
            TextureOptions::LINEAR,
        );
        self.selected = self.pins.len();
        self.pins.push(Pin {
            texture,
            image: Arc::new(img),
            id,
            zoom: 1.,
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
                ctx.send_viewport_cmd(Cmd::MinInnerSize(vec2(490., 430.)));
                ctx.send_viewport_cmd(Cmd::InnerSize(vec2(580., 490.)));
                #[cfg(windows)]
                {
                    ctx.send_viewport_cmd(Cmd::MousePassthrough(false));
                    ctx.send_viewport_cmd(Cmd::OuterPosition(pos2(64., 64.)));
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
        if k == 5 {
            self.pending = None;
            self.region = None;
            if let Some(stop) = &self.stop {
                stop.store(true, Ordering::Release);
                self.info = "Finishing…".into();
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
        let below = absolute.bottom() + 58. < sel.screen.bottom();
        let above = absolute.top() - 58. > sel.screen.top();
        self.bar = if below || above {
            Some(pos2(
                absolute.left().min(sel.screen.right() - 320.),
                if below {
                    absolute.bottom() + 6.
                } else {
                    absolute.top() - 54.
                },
            ))
        } else {
            None
        };
        ensure!(
            self.bar.is_some() || !self.hotkeys.contains("KeyS") || !self.fallback,
            "请为停止按钮留出 60 像素"
        );
        self.border = Some(absolute);
        self.live = false;
        self.busy = true;
        self.info = "Starting…".into();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(stop.clone());
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                capture::run(area, mode, stop, |s| send(&tx, &ctx, Event::Status(s)))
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
                abs.left().min(sel.screen.right() - 320.),
                if abs.bottom() + 58. < sel.screen.bottom() {
                    abs.bottom() + 6.
                } else {
                    (abs.top() - 54.).max(sel.screen.top())
                },
            );
            toolbar(ctx, pos, |ui| {
                ui.colored_label(ORANGE, "MP4  待录制");
                start = ui.button("开始录制").clicked();
                cancel = ui.button("取消").clicked()
                    || ui.input(|i| i.key_pressed(Key::Escape) || i.viewport().close_requested());
            });
            if cancel {
                self.region = None;
            } else if start && let Err(e) = self.start(ctx) {
                self.panel(ctx, true);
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
            self.info = e.to_string();
        }
    }
    fn action(&mut self, ctx: &Context, act: usize) {
        let img = self.pins.get(self.selected).map(|p| p.image.clone());
        if act == 2 {
            self.panel(ctx, true);
        }
        if act <= 1 {
            let Some(img) = img else { return };
            self.info = if act == 0 {
                copy(&img)
            } else {
                save::image(&img)
            }
            .unwrap_or_else(|e| {
                self.panel(ctx, true);
                e.to_string()
            });
            return;
        }
        if self.busy {
            return;
        }
        let mut s = if self.selection_text.is_empty() {
            self.words.clone()
        } else {
            self.selection_text.clone()
        };
        let mode = self.translation;
        if act == 3 && mode == Translation::Online {
            self.confirm = Some(s);
            return;
        }
        if act == 4 {
            let Some(value) = self.confirm.take() else {
                return;
            };
            s = value;
        }
        self.busy = true;
        self.info = if act == 2 {
            "正在本地识别…"
        } else {
            match mode {
                Translation::Offline => "Offline · preparing / translating",
                Translation::Online => "Sending to MyMemory…",
                Translation::Local => "Translating on localhost…",
            }
        }
        .into();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let r = std::panic::catch_unwind(|| {
                if act == 2 {
                    text::recognize((*img.context("Choose a pin")?).clone()).map(Output::Words)
                } else {
                    if act == 5 {
                        translate::install(translate::direction(&s))?;
                    }
                    translate::run(&s, mode).map(Output::Translation)
                }
            })
            .unwrap_or_else(|_| Err(anyhow::anyhow!("Text worker failed")));
            send(&tx, &ctx, Event::Job(r));
        });
    }
    fn pins(&mut self, ctx: &Context) {
        let mut close = None;
        let mut action = None;
        for (i, pin) in self.pins.iter_mut().enumerate() {
            let base = pin.texture.size_vec2();
            let fit = (640. / base.x.max(base.y)).min(1.);
            let build = ViewportBuilder::default()
                .with_title(format!("PinLite-{}-{:?}", std::process::id(), pin.id))
                .with_taskbar(false)
                .with_decorations(false)
                .with_inner_size((base * fit * pin.zoom).max(vec2(32., 32.)))
                .with_always_on_top()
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
                        c.send_viewport_cmd(Cmd::InnerSize(
                            (base * fit * pin.zoom).max(vec2(32., 32.)),
                        ));
                    }
                    r.context_menu(|ui| {
                        for (a, name) in [
                            "复制图片    Ctrl+C",
                            "另存为…    Ctrl+S",
                            "识别文字与翻译    Ctrl+T",
                        ]
                        .iter()
                        .enumerate()
                        {
                            if ui.button(*name).clicked() {
                                action = Some((i, a));
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        ui.label("不透明度");
                        ui.add(Slider::new(&mut pin.alpha, 15..=100).suffix("%"));
                        ui.horizontal(|ui| {
                            for n in [25, 55, 100] {
                                ui.selectable_value(&mut pin.alpha, n, format!("{n}%"));
                            }
                        });
                        ui.separator();
                        if ui.button("关闭贴图").clicked() {
                            close = Some(i);
                        }
                    });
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
fn toolbar(ctx: &Context, pos: Pos2, mut draw: impl FnMut(&mut Ui)) {
    let b = ViewportBuilder::default()
        .with_position(pos)
        .with_inner_size(vec2(320., 46.))
        .with_taskbar(false)
        .with_always_on_top()
        .with_decorations(false)
        .with_resizable(false);
    ctx.show_viewport_immediate(ViewportId::from_hash_of("bar"), b, |c, _| {
        CentralPanel::default()
            .frame(Frame::new().fill(INK).inner_margin(7))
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
                        self.info = e.to_string()
                    }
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
                    }
                    match res {
                        Ok(Output::Image(img)) => self.pin(ctx, img),
                        Ok(Output::Saved(p)) => {
                            self.info = save::recording(&p).unwrap_or_else(|e| format!("{e:#}"));
                            if p.exists() {
                                self.panel(ctx, true);
                            }
                        }
                        Ok(Output::Words(t)) => {
                            ctx.request_repaint();
                            self.words = t;
                            self.translated.clear();
                            self.selection_text.clear();
                            self.info = "选中文字即可复制或翻译".into();
                        }
                        Ok(Output::Translation(t)) => {
                            ctx.request_repaint();
                            self.translated = t;
                            self.info = "翻译完成".into();
                        }
                        Err(e) => {
                            self.info = format!("{e:#}");
                            self.panel(ctx, true);
                        }
                    }
                }
            }
        }
        if self.quit && self.stop.is_none() {
            ctx.send_viewport_cmd(Cmd::Close);
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if !self.fallback || self.stop.is_some() {
                ctx.send_viewport_cmd(Cmd::CancelClose);
                self.panel(ctx, false);
            }
            if self.fallback {
                let _ = self.key(ctx, tray::QUIT);
            }
        }
        self.selector(ctx);
        self.pins(ctx);
        if let Some(rect) = self.border {
            outline(ctx, rect, if self.live { RED } else { ORANGE });
            if let Some(pos) = self.bar {
                let mut stop = false;
                toolbar(ctx, pos, |ui| {
                    stop = ui.button("停止   Ctrl+Alt+S").clicked()
                        || ui.input(|i| i.viewport().close_requested());
                    ui.colored_label(RED, &self.info);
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
        let mut key = None;
        let mut act = None;
        CentralPanel::default()
            .frame(Frame::new().fill(INK).inner_margin(18))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(7., 8.);
                ui.horizontal(|ui|{
                    ui.colored_label(TEAL,RichText::new("PinLite").size(20.).strong());
                    ui.label("文字识别与翻译");
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        if ui.button("关闭所有贴图").clicked(){self.pins.clear();self.selected=0;}
                    });
                });
                ui.separator();
                if self.fallback {
                    ui.horizontal_wrapped(|ui|{
                        for (i,name) in ["截图","贴图","GIF","录屏","长截图","停止"].iter().enumerate(){
                            if ui.button(*name).clicked(){key=Some(i);}
                        }
                    });
                }
                if !self.hotkeys.is_empty() {
                    ui.colored_label(ORANGE, format!("快捷键不可用 {}", self.hotkeys));
                }
                ui.separator();
                ui.horizontal(|ui|{
                    ui.strong("原文");
                    if ui.add_enabled(!self.pins.is_empty()&&!self.busy,Button::new("识别当前贴图")).clicked(){act=Some(2);}
                                        if ui.button("复制").clicked() {
                        ctx.copy_text(if self.selection_text.is_empty() {
                            self.words.clone()
                        } else {
                            self.selection_text.clone()
                        });
                    }
                });
                ui.horizontal_wrapped(|ui|{
                    egui::ComboBox::from_id_salt("translation-mode").selected_text(match self.translation{Translation::Offline=>"离线翻译",Translation::Online=>"在线翻译",Translation::Local=>"本机服务"}).show_ui(ui,|ui|{
                        ui.selectable_value(&mut self.translation,Translation::Offline,"离线 · Firefox");
                        ui.selectable_value(&mut self.translation,Translation::Online,"在线 · MyMemory");
                        ui.selectable_value(&mut self.translation,Translation::Local,"本机 · LibreTranslate");
                    });
                    let input=if self.selection_text.is_empty(){&self.words}else{&self.selection_text};
                    let pair=translate::direction(input);
                    let needs=self.translation==Translation::Offline && !translate::installed(pair);
                    if ui
                        .add_enabled(
                            !self.words.is_empty() && !self.busy,
                            Button::new(if needs{format!("安装 {pair} (约 33 MB) 并翻译")}else{format!("翻译 {pair}")}),
                        )
                        .on_hover_text("Offline packs download from Mozilla. Online asks before sending text. Local uses 127.0.0.1:5000.")
                        .clicked()
                    {
                        act = Some(if needs{5}else{3})
                    }
                });
                ScrollArea::vertical().max_height(130.).show(ui, |ui| {
                    let edit = TextEdit::multiline(&mut self.words)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY)
                        .hint_text("右键贴图识别文字，也可以直接粘贴原文")
                        .show(ui);
                    if let Some(r) = edit.cursor_range {
                        self.selection_text = self
                            .words
                            .chars()
                            .skip(r.as_sorted_char_range().start)
                            .take(r.as_sorted_char_range().len())
                            .collect();
                    }
                });
                if !self.translated.is_empty() {
                    ScrollArea::vertical()
                        .id_salt("translation")
                        .max_height(110.)
                        .show(ui, |ui| {
                            ui.add(Label::new(&self.translated).selectable(true));
                        });
                }
                ui.colored_label(TEAL, &self.info);
            });
        if self.translation != Translation::Online {
            self.confirm = None;
        }
        if let Some(input) = self.confirm.clone() {
            egui::Window::new("确认发送给 MyMemory？")
                .collapsible(false)
                .resizable(false)
                .default_width(360.)
                .show(ctx, |ui| {
                    ui.label("仅发送下方文字至 api.mymemory.translated.net，请勿发送敏感内容。");
                    ScrollArea::vertical().max_height(120.).show(ui, |ui| {
                        ui.label(input);
                    });
                    ui.horizontal(|ui| {
                        if ui.button("取消").clicked() {
                            self.confirm = None;
                        }
                        if ui.button("发送并翻译").clicked() {
                            act = Some(4);
                        }
                    });
                });
        }
        if let Some(k) = key
            && let Err(e) = self.key(ctx, k)
        {
            self.info = format!("{e:#}")
        }
        if let Some(a) = act {
            self.action(ctx, a)
        }
    }
}
pub fn run() -> Result<()> {
    let viewport = ViewportBuilder::default();
    #[cfg(windows)]
    let viewport = viewport.with_position(PARKED);
    let opts = eframe::NativeOptions {
        viewport: viewport
            .with_title("PinLite")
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
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

#[cfg(windows)]
fn window_alpha(id: ViewportId, alpha: u8) -> bool {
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
            return false;
        }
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
