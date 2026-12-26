use crate::translate::{self, Mode as Translation};
use crate::{
    capture::{self, Area, Mode, Output},
    text,
};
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
    alpha: bool,
}
struct Selection {
    mode: Mode,
    origin: Option<Pos2>,
    area: Option<Rect>,
    display: xcap::Monitor,
    screen: Rect,
    offset: Vec2,
}
struct App {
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
    international: bool,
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
    ctx.request_repaint();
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
        Self {
            _manager: manager,
            tx,
            rx,
            pins: vec![],
            counter: 0,
            selected: 0,
            info: "Ready · drag to select a region".into(),
            words: String::new(),
            translated: String::new(),
            region: None,
            stop: None,
            busy: false,
            hotkeys: missing,
            border: None,
            live: false,
            selection_text: String::new(),
            international: false,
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
            alpha: false,
        });
        self.info = format!("Pinned · {w} × {h}");
    }
    fn key(&mut self, ctx: &Context, k: usize) -> Result<()> {
        if k == 5 {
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
        self.region = Some(Selection {
            mode,
            origin: None,
            area: None,
            display,
            screen,
            offset: Vec2::ZERO,
        });
        self.info = format!("{mode:?} · drag a region or Esc");
        Ok(())
    }
    fn start(&mut self, ctx: &Context) -> Result<()> {
        let sel = self.region.take().context("No selection")?;
        let r = sel
            .area
            .context("No area")?
            .translate(sel.offset)
            .intersect(Rect::from_min_size(Pos2::ZERO, sel.screen.size()));
        ensure!(r.is_positive(), "Selection outside primary display");
        let mode = sel.mode;
        let (w, h) = (sel.display.width()?, sel.display.height()?);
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
        let absolute = r.translate(sel.screen.min.to_vec2());
        let below = absolute.bottom() + 58. < sel.screen.bottom();
        let above = absolute.top() - 58. > sel.screen.top();
        if mode == Mode::Shot || (!below && !above && !self.hotkeys.contains("KeyS")) {
            ctx.send_viewport_cmd(Cmd::Minimized(true));
        } else {
            ensure!(
                above || below,
                "Leave 60 px above or below for Stop, or enable Ctrl+Alt+S"
            );
            ctx.send_viewport_cmd(Cmd::InnerSize(vec2(320., 46.)));
            ctx.send_viewport_cmd(Cmd::OuterPosition(pos2(
                absolute.left().min(sel.screen.right() - 320.),
                if below {
                    absolute.bottom() + 6.
                } else {
                    absolute.top() - 54.
                },
            )));
        }
        if mode != Mode::Shot {
            self.border = Some(absolute);
        }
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
        let mut cancel = false;
        let mut start = false;
        let builder = ViewportBuilder::default()
            .with_title("PinLite selection")
            .with_position(sel.screen.min)
            .with_inner_size(sel.screen.size())
            .with_decorations(false)
            .with_always_on_top()
            .with_transparent(true)
            .with_resizable(false);
        ctx.show_viewport_immediate(ViewportId::from_hash_of("selection"), builder, |c, _| {
            cancel = c.input(|i| {
                i.key_pressed(Key::Escape)
                    || i.pointer.secondary_clicked()
                    || i.viewport().close_requested()
            });
            let bounds = c.screen_rect();
            if let Some(inner) = c.input(|i| i.viewport().inner_rect) {
                sel.offset = inner.min - sel.screen.min;
            }
            let p = c.layer_painter(LayerId::background());
            let pending = sel.area.is_some();
            if !pending {
                c.set_cursor_icon(CursorIcon::Crosshair);
                c.input(|i| {
                    if i.pointer.primary_pressed() {
                        sel.origin = i.pointer.interact_pos()
                    }
                    if let (Some(a), Some(b)) = (sel.origin, i.pointer.interact_pos()) {
                        let r = Rect::from_two_pos(a, b).intersect(bounds);
                        if i.pointer.primary_released() {
                            if r.width() >= 32. && r.height() >= 32. {
                                sel.area = Some(r);
                                start = sel.mode != Mode::Video;
                            } else {
                                sel.origin = None
                            }
                        }
                    }
                });
            }
            let r = sel.area.or_else(|| {
                sel.origin
                    .zip(c.pointer_latest_pos())
                    .map(|(a, b)| Rect::from_two_pos(a, b).intersect(bounds))
            });
            let shade = Color32::from_black_alpha(110);
            if let Some(r) = r {
                for part in [
                    Rect::from_min_max(bounds.min, pos2(bounds.right(), r.top())),
                    Rect::from_min_max(pos2(bounds.left(), r.bottom()), bounds.max),
                    Rect::from_min_max(pos2(bounds.left(), r.top()), r.left_bottom()),
                    Rect::from_min_max(r.right_top(), pos2(bounds.right(), r.bottom())),
                ] {
                    p.rect_filled(part, 0., shade);
                }
                p.rect_stroke(
                    r,
                    0.,
                    Stroke::new(3_f32, if pending { ORANGE } else { TEAL }),
                    StrokeKind::Outside,
                );
            } else {
                p.rect_filled(bounds, 0., shade);
            }
            let title = if pending {
                "MP4  ·  Ctrl+Alt+R to start"
            } else {
                match sel.mode {
                    Mode::Gif => "GIF   /   Release to record",
                    Mode::Video => "MP4   /   Select, then start",
                    Mode::Shot => "PIN   /   Drag a region",
                    Mode::Scroll => "SCROLL   /   Select content, then scroll slowly",
                }
            };
            AreaUi::new(Id::new("hint"))
                .anchor(Align2::CENTER_TOP, vec2(0., 48.))
                .show(c, |ui| {
                    Frame::new()
                        .fill(INK)
                        .inner_margin(12)
                        .corner_radius(10)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(title).color(Color32::WHITE).strong());
                                if pending && ui.button("Start recording").clicked() {
                                    start = true;
                                }
                                if ui.button("Cancel · Esc").clicked() {
                                    cancel = true;
                                }
                            });
                        });
                });
        });
        if cancel {
            self.region = None;
            self.info = "Cancelled".into()
        } else if start && let Err(e) = self.start(ctx) {
            self.info = e.to_string();
        }
    }
    fn action(&mut self, ctx: &Context, act: usize) {
        let img = self.pins.get(self.selected).map(|p| p.image.clone());
        if act <= 1 {
            let Some(img) = img else { return };
            self.info = if act == 0 {
                copy(&img)
            } else {
                capture::save(&img).map(|p| p.display().to_string())
            }
            .unwrap_or_else(|e| e.to_string());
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
            "Reading locally…"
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
                .with_title("PinLite · Pin")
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
                    Color32::from_white_alpha(if pin.alpha { 140 } else { 255 }),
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
                    let scroll = c.input(|v| v.raw_scroll_delta.y);
                    if scroll != 0. {
                        pin.zoom = (pin.zoom * (scroll * 0.005).exp()).clamp(0.1, 6.);
                        c.send_viewport_cmd(Cmd::InnerSize(
                            (base * fit * pin.zoom).max(vec2(32., 32.)),
                        ));
                    }
                    r.context_menu(|ui| {
                        for (a, name) in ["Copy", "Save PNG", "OCR"].iter().enumerate() {
                            if ui.button(*name).clicked() {
                                action = Some((i, a));
                                ui.close_menu();
                            }
                        }
                        ui.checkbox(&mut pin.alpha, "Translucent");
                        if ui.button("Close").clicked() {
                            close = Some(i);
                        }
                    });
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
use egui::Area as AreaUi;
impl eframe::App for App {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if !self.international
            && (!self.words.is_ascii()
                || !self.translated.is_ascii()
                || self.info.chars().any(|ch| ch as u32 > 0x3000))
        {
            self.international = true;
            fonts(ctx);
        }
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Event::Key(k) => {
                    if let Err(e) = self.key(ctx, k) {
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
                        ctx.send_viewport_cmd(Cmd::Minimized(false));
                        ctx.send_viewport_cmd(Cmd::InnerSize(vec2(510., 400.)));
                        ctx.send_viewport_cmd(Cmd::OuterPosition(pos2(70., 85.)));
                    }
                    match res {
                        Ok(Output::Image(img)) => self.pin(ctx, img),
                        Ok(Output::Saved(p)) => self.info = format!("Saved {}", p.display()),
                        Ok(Output::Words(t)) => {
                            ctx.request_repaint();
                            self.words = t;
                            self.translated.clear();
                            self.selection_text.clear();
                            self.info = "Select text below to copy or translate".into();
                        }
                        Ok(Output::Translation(t)) => {
                            ctx.request_repaint();
                            self.translated = t;
                            self.info = "Translated locally".into();
                        }
                        Err(e) => self.info = format!("{e:#}"),
                    }
                }
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.stop.is_some() {
            ctx.send_viewport_cmd(Cmd::CancelClose);
            let _ = self.key(ctx, 5);
        }
        self.selector(ctx);
        self.pins(ctx);
        if let Some(rect) = self.border {
            let r = rect.expand(4.);
            let b = ViewportBuilder::default()
                .with_title("PinLite outline")
                .with_position(r.min)
                .with_inner_size(r.size())
                .with_always_on_top()
                .with_decorations(false)
                .with_transparent(true)
                .with_active(false)
                .with_mouse_passthrough(true);
            ctx.show_viewport_immediate(ViewportId::from_hash_of("outline"), b, |c, _| {
                c.layer_painter(LayerId::background()).rect_stroke(
                    c.screen_rect(),
                    0.,
                    Stroke::new(3_f32, if self.live { RED } else { ORANGE }),
                    StrokeKind::Inside,
                );
            });
        }
        let mut key = None;
        let mut act = None;
        CentralPanel::default()
            .frame(Frame::new().fill(INK).inner_margin(10))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(7., 8.);
                if self.stop.is_some() {
                    ui.horizontal(|ui| {
                        if ui.button("Stop   Ctrl+Alt+S").clicked() {
                            key = Some(5)
                        }
                        ui.colored_label(RED, &self.info);
                    });
                    return;
                }
                ui.horizontal(|ui| {
                    let header = ui.add_sized(
                        [ui.available_width() - 74., 30.],
                        Label::new(
                            RichText::new("PinLite    /    Capture studio")
                                .color(TEAL)
                                .size(18.)
                                .strong(),
                        )
                        .sense(Sense::drag()),
                    );
                    if header.drag_started() {
                        ctx.send_viewport_cmd(Cmd::StartDrag);
                    }
                    if ui.button("—").clicked() {
                        ctx.send_viewport_cmd(Cmd::Minimized(true));
                    }
                    if ui.button("×").clicked() {
                        ctx.send_viewport_cmd(Cmd::Close);
                    }
                });
                ui.add_enabled_ui(!self.busy, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (i, name) in
                            ["Pin · P", "Paste · V", "GIF · G", "Video · R", "Scroll · L"]
                                .iter()
                                .enumerate()
                        {
                            if ui.add_sized([88., 34.], Button::new(*name)).clicked() {
                                key = Some(i)
                            }
                        }
                    });
                });
                ui.small(
                    "Ctrl + Alt + key     /     S stops capture     /     Esc cancels selection",
                );
                if !self.hotkeys.is_empty() {
                    ui.colored_label(ORANGE, format!("Unavailable: {}", self.hotkeys));
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{} pins", self.pins.len()));
                    ui.add_enabled_ui(!self.pins.is_empty() && !self.busy, |ui| {
                        for (i, t) in ["Copy image", "Save PNG", "Read text"].iter().enumerate() {
                            if ui.button(*t).clicked() {
                                act = Some(i)
                            }
                        }
                        if ui.button("Close pins").clicked() {
                            self.pins.clear();
                            self.selected = 0;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.strong("Text");
                    if ui.button("Copy").clicked() {
                        ctx.copy_text(if self.selection_text.is_empty() {
                            self.words.clone()
                        } else {
                            self.selection_text.clone()
                        });
                    }
                    egui::ComboBox::from_id_salt("translation-mode").selected_text(format!("{:?}",self.translation)).show_ui(ui,|ui|{
                        ui.selectable_value(&mut self.translation,Translation::Offline,"Offline · Firefox");
                        ui.selectable_value(&mut self.translation,Translation::Online,"Online · MyMemory");
                        ui.selectable_value(&mut self.translation,Translation::Local,"Local · LibreTranslate");
                    });
                    let input=if self.selection_text.is_empty(){&self.words}else{&self.selection_text};
                    let pair=translate::direction(input);
                    let needs=self.translation==Translation::Offline && !translate::installed(pair);
                    if ui
                        .add_enabled(
                            !self.words.is_empty() && !self.busy,
                            Button::new(if needs{format!("Install {pair} (~33 MB) + translate")}else{format!("Translate {pair}")}),
                        )
                        .on_hover_text("Offline packs download from Mozilla. Online asks before sending text. Local uses 127.0.0.1:5000.")
                        .clicked()
                    {
                        act = Some(if needs{5}else{3})
                    }
                });
                ScrollArea::vertical().max_height(110.).show(ui, |ui| {
                    let edit = TextEdit::multiline(&mut self.words)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .hint_text("Read text from a pin or paste text here")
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
                        .max_height(50.)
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
            egui::Window::new("Send this text to MyMemory?").collapsible(false).resizable(false).default_width(360.).show(ctx,|ui|{
                ui.label("Online translation sends only the text below to api.mymemory.translated.net. Avoid sensitive data.");
                ScrollArea::vertical().max_height(120.).show(ui,|ui|{ui.label(input);});
                ui.horizontal(|ui|{
                    if ui.button("Cancel").clicked(){self.confirm=None;}
                    if ui.button("Send and translate").clicked(){act=Some(4);}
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
        if self.busy || self.region.is_some() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }
}
pub fn run() -> Result<()> {
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("PinLite")
            .with_inner_size(vec2(510., 400.))
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top(),
        ..Default::default()
    };
    eframe::run_native(
        "PinLite",
        opts,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
