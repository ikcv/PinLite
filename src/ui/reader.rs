use super::*;

#[derive(Default)]
pub(super) struct Reader {
    pub photo: Option<TextureHandle>,
    pub lines: Vec<pure_onnx_ocr::OcrResult>,
    pub original: Vec2,
    pub translation_open: bool,
    pub auto: bool,
    from_photo: bool,
    anchor: Option<Pos2>,
    zoom: f32,
    pan: Vec2,
    selected: Vec<(usize, f32, f32)>,
    highlight: bool,
    copied: bool,
    pub error: bool,
}

fn fit(bounds: Rect, size: Vec2) -> Rect {
    let scale = (bounds.width() / size.x).min(bounds.height() / size.y);
    Rect::from_center_size(bounds.center(), size * scale)
}
fn columns(bounds: Rect) -> (Rect, Rect, Rect) {
    let content = bounds.shrink(14.);
    let left = Rect::from_min_max(content.min, pos2(content.center().x - 8., content.bottom()));
    let right = Rect::from_min_max(
        pos2(content.center().x + 8., content.top()),
        content.max - vec2(0., 44.),
    );
    let bar = Rect::from_min_max(right.left_bottom() + vec2(0., 12.), content.max);
    (left, right, bar)
}
// OCR gives one polygon per line. Scale glyph advances into the detected span.
fn partial(text: &str, edges: &[f32], a: f32, b: f32) -> (String, f32, f32) {
    let n = edges.len() - 1;
    let nearest = |x: f32| edges.partition_point(|&v| v < x).min(n);
    let left = a.min(b).clamp(0., 1.);
    let right = a.max(b).clamp(0., 1.);
    let snap = |x: f32| {
        let k = nearest(x);
        if k > 0 && x - edges[k - 1] < edges[k] - x {
            k - 1
        } else {
            k
        }
    };
    let start = snap(left).min(n - 1);
    let end = snap(right).max(start + 1);
    (
        text.chars().skip(start).take(end - start).collect(),
        edges[start],
        edges[end],
    )
}
impl Reader {
    pub fn new(pin: &Pin, auto: bool) -> Self {
        Self {
            photo: Some(pin.texture.clone()),
            original: vec2(pin.image.width() as f32, pin.image.height() as f32),
            auto,
            highlight: true,
            ..Self::default()
        }
    }
    fn preview(&mut self, ui: &mut Ui, bounds: Rect, selection: &mut String, words: &str) {
        let Some(photo) = &self.photo else { return };
        let base = fit(bounds, self.original);
        if self.zoom == 0. {
            self.zoom = 1.;
        }
        if let Some(mouse) = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|m| bounds.contains(*m))
        {
            let delta = ui.input(|i| i.raw_scroll_delta.y);
            if delta != 0. {
                let next = (self.zoom * (delta * 0.005).exp()).clamp(0.25, 12.);
                let offset = mouse - base.center();
                self.pan = offset - (offset - self.pan) * (next / self.zoom);
                self.zoom = next;
            }
            if ui.input(|i| i.pointer.middle_down()) {
                self.pan += ui.input(|i| i.pointer.delta());
            }
        }
        let size = base.size() * self.zoom;
        let limit = ((size - bounds.size()) * 0.5).max(Vec2::ZERO);
        self.pan = self.pan.clamp(-limit, limit);
        let dst = Rect::from_center_size(base.center() + self.pan, size);
        let unit = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        let p = ui.painter_at(bounds);
        p.image(photo.id(), dst, unit, Color32::WHITE);
        let boxes: Vec<_> = self
            .lines
            .iter()
            .map(|line| {
                let mut r = Rect::NOTHING;
                for pt in line.bounding_box.exterior().coords() {
                    r.extend_with(
                        dst.min + vec2(pt.x as f32, pt.y as f32) / self.original * dst.size(),
                    );
                }
                r.intersect(dst)
            })
            .collect();
        let control =
            Rect::from_center_size(bounds.right_bottom() - vec2(20., 20.), Vec2::splat(28.));
        let response = ui.interact(
            dst.intersect(bounds),
            ui.id().with("photo"),
            Sense::click_and_drag(),
        );
        let button = ui
            .interact(control, ui.id().with("live"), Sense::click())
            .on_hover_text("切换文字高亮");
        if button.clicked() {
            self.highlight = !self.highlight;
        }
        response.context_menu(|ui| {
            self.copied |= copy_item(
                ui,
                "复制",
                if selection.is_empty() {
                    words
                } else {
                    selection
                },
            );
            if ui.button("恢复适应窗口").clicked() {
                self.zoom = 1.;
                self.pan = Vec2::ZERO;
                ui.close_menu();
            }
        });
        if response.hovered() && !button.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        if (response.clicked() || response.dragged_by(PointerButton::Primary))
            && let Some(pos) = response.interact_pointer_pos()
        {
            if response.drag_started() || response.clicked() {
                self.anchor = ui.input(|i| i.pointer.press_origin()).or(Some(pos));
            }
            let area = Rect::from_two_pos(self.anchor.unwrap_or(pos), pos).expand(0.5);
            self.selected.clear();
            let mut chosen = Vec::new();
            for (i, r) in boxes.iter().enumerate() {
                if !r.is_positive() || !r.intersects(area) {
                    continue;
                }
                let line = &self.lines[i].text;
                let n = line.chars().count();
                if n == 0 {
                    continue;
                }
                let (part, start, end) = if response.clicked() || area.width() < 3. {
                    (line.clone(), 0., 1.)
                } else {
                    let layout =
                        p.layout_no_wrap(line.clone(), FontId::proportional(16.), Color32::BLACK);
                    let row = &layout.rows[0];
                    let width = row.x_offset(n).max(1.);
                    let edges = (0..=n).map(|k| row.x_offset(k) / width).collect::<Vec<_>>();
                    partial(
                        line,
                        &edges,
                        (area.left() - r.left()) / r.width(),
                        (area.right() - r.left()) / r.width(),
                    )
                };
                chosen.push(part);
                self.selected.push((i, start, end));
            }
            self.from_photo = !chosen.is_empty();
            *selection = chosen.join("\n");
            if let Some(focus) = ui.memory(|m| m.focused()) {
                ui.memory_mut(|m| m.surrender_focus(focus));
            }
            self.translation_open = false;
            self.copied = false;
        }
        if self.highlight && !boxes.is_empty() {
            p.rect_filled(dst, 0., Color32::from_black_alpha(56));
        }
        for (i, b) in boxes.iter().enumerate() {
            if !b.is_positive() {
                continue;
            }
            if self.highlight {
                let r = b.expand(2.).intersect(dst);
                let uv = Rect::from_min_max(
                    ((r.min - dst.min) / dst.size()).to_pos2(),
                    ((r.max - dst.min) / dst.size()).to_pos2(),
                );
                p.image(photo.id(), r, uv, Color32::WHITE);
            }
            if self.from_photo
                && let Some(&(_, start, end)) = self.selected.iter().find(|v| v.0 == i)
            {
                let range = Rect::from_min_max(
                    pos2(b.left() + start * b.width(), b.top()),
                    pos2(b.left() + end * b.width(), b.bottom()),
                );
                p.rect_filled(range, 2., Color32::from_rgba_unmultiplied(0, 122, 255, 85));
            }
        }
        p.circle_filled(
            control.center(),
            14.,
            if self.highlight {
                Color32::from_rgb(0, 135, 245)
            } else {
                Color32::GRAY
            },
        );
        let c = control.center();
        for y in [-3., 0., 3.] {
            p.line_segment(
                [c + vec2(-5., y), c + vec2(5., y)],
                Stroke::new(1.3_f32, Color32::WHITE),
            );
        }
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                let a = c + vec2(8. * x, 7. * y);
                p.line_segment(
                    [a, a - vec2(3. * x, 0.)],
                    Stroke::new(1_f32, Color32::WHITE),
                );
                p.line_segment(
                    [a, a - vec2(0., 3. * y)],
                    Stroke::new(1_f32, Color32::WHITE),
                );
            }
        }
    }
}
impl App {
    fn source(&self) -> &str {
        if self.selection_text.is_empty() {
            &self.words
        } else {
            &self.selection_text
        }
    }
    pub(super) fn reader_ui(&mut self, ctx: &Context) {
        let mut act = None;
        let mut key = None;
        CentralPanel::default()
            .frame(Frame::new().fill(Color32::WHITE))
            .show(ctx, |ui| {
                let mut bounds = ui.max_rect();
                if self.fallback {
                    ui.horizontal_wrapped(|ui| {
                        for (i, title) in tray::entries(self.tray_active, &self.hotkeys) {
                            if ui.button(title.split("    ").next().unwrap()).clicked() {
                                key = Some(i);
                            }
                        }
                    });
                    bounds.min.y = ui.cursor().top();
                }
                let (left, right, bar) = columns(bounds);
                self.reader
                    .preview(ui, left, &mut self.selection_text, &self.words);
                ui.painter().rect_stroke(
                    right,
                    0.,
                    Stroke::new(1_f32, Color32::from_gray(218)),
                    StrokeKind::Inside,
                );
                ui.scope_builder(UiBuilder::new().max_rect(right.shrink(12.)), |ui| {
                    ui.set_clip_rect(right.shrink(1.));
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let edit = TextEdit::multiline(&mut self.words)
                                .id_salt("transcript")
                                .font(FontId::proportional(16.))
                                .text_color(Color32::BLACK)
                                .frame(false)
                                .desired_width(f32::INFINITY)
                                .desired_rows(1)
                                .hint_text("未识别到文字，可粘贴文字")
                                .show(ui);
                            if edit.response.has_focus()
                                && (edit.response.clicked()
                                    || edit.response.changed()
                                    || ui.input(|i| {
                                        i.pointer.primary_down()
                                            && i.pointer
                                                .hover_pos()
                                                .is_some_and(|p| right.contains(p))
                                            || !i.keys_down.is_empty()
                                    }))
                            {
                                self.reader.from_photo = false;
                                self.reader.translation_open = false;
                                self.reader.copied = false;
                            }
                            if !self.reader.from_photo
                                && let Some(r) = edit.cursor_range
                            {
                                let range = r.as_sorted_char_range();
                                self.selection_text = self
                                    .words
                                    .chars()
                                    .skip(range.start)
                                    .take(range.len())
                                    .collect();
                            }
                            edit.response.context_menu(|ui| {
                                if copy_item(ui, "复制", self.source()) {
                                    self.reader.copied = true;
                                }
                            });
                        });
                });
                let hint = if self.busy || self.reader.error {
                    &self.info
                } else if self.reader.copied {
                    "已复制"
                } else if self.reader.from_photo {
                    "已选图中文字"
                } else if !self.selection_text.is_empty() {
                    "已选部分文字"
                } else {
                    "未选中时使用全文"
                }
                .to_owned();
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(bar)
                        .layout(Layout::right_to_left(Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 10.;
                        let translate =
                            ui.add_sized([76., 26.], Button::new("翻译").corner_radius(6));
                        if translate.clicked() && !self.busy && !self.source().is_empty() {
                            self.reader.translation_open = true;
                            act = Some(3);
                        }
                        if ui
                            .add_sized([52., 26.], Button::new("复制").corner_radius(6))
                            .clicked()
                            && !self.source().is_empty()
                        {
                            ctx.copy_text(self.source().to_string());
                            self.reader.copied = true;
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(
                                Label::new(RichText::new(&hint).color(Color32::GRAY)).truncate(),
                            )
                            .on_hover_text(hint);
                        });
                    },
                );
                if self.reader.from_photo && ctx.input(|i| i.events.contains(&egui::Event::Copy)) {
                    ctx.copy_text(self.selection_text.clone());
                    self.reader.copied = true;
                }
            });
        if self.reader.translation_open {
            let mut open = true;
            egui::Window::new("本机翻译")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(360.)
                .anchor(Align2::RIGHT_BOTTOM, vec2(-14., -58.))
                .show(ctx, |ui| {
                    if self.busy || self.reader.error {
                        ui.label(&self.info);
                    }
                    if !self.translated.is_empty() {
                        ui.separator();
                        ScrollArea::vertical()
                            .id_salt("translated")
                            .max_height(220.)
                            .show(ui, |ui| {
                                ui.add(Label::new(&self.translated).selectable(true))
                                    .context_menu(|ui| {
                                        copy_item(ui, "复制译文", &self.translated);
                                    });
                            });
                        if ui.button("复制译文").clicked() {
                            ctx.copy_text(self.translated.clone());
                        }
                    }
                });
            if !open {
                self.reader.translation_open = false;
            }
        }
        if let Some(k) = key
            && let Err(e) = self.key(ctx, k)
        {
            self.info = e.to_string();
            self.reader.error = true;
        }
        if let Some(a) = act {
            self.action(ctx, a);
        }
    }
}
#[test]
fn mac_reader_geometry() {
    for size in [vec2(860., 520.), vec2(780., 330.), vec2(1200., 740.)] {
        let (a, b, bar) = columns(Rect::from_min_size(Pos2::ZERO, size));
        assert_eq!(a.width(), b.width());
        assert_eq!(b.left() - a.right(), 16.);
        assert_eq!(bar.bottom(), a.bottom());
        assert_eq!(bar.height(), 32.);
        for image in [vec2(420., 1000.), vec2(1200., 400.)] {
            let rect = fit(a, image);
            assert!(a.expand(0.01).contains_rect(rect));
            assert!(rect.center().distance(a.center()) < 0.01);
        }
    }
}

#[test]
fn pin_menu_matches_appkit() {
    let mac = include_str!("../../macos/src/ui.m");
    let mut body = mac
        .split("-(void)rightMouseDown:")
        .nth(1)
        .unwrap()
        .split("[NSMenu popUp")
        .next()
        .unwrap();
    assert_eq!(body.matches("entry(m,").count(), PIN_MENU.len());
    for (name, _) in PIN_MENU {
        body = body.split_once(name).unwrap().1;
    }
}

#[test]
#[ignore = "Set PINLITE_TEST_IMAGE to a synthetic line and PINLITE_MODELS to the OCR directory"]
fn photo_click() {
    let img = image::open(std::env::var_os("PINLITE_TEST_IMAGE").unwrap())
        .unwrap()
        .into_rgba8();
    let ctx = Context::default();
    let (w, h) = img.dimensions();
    let texture = ctx.load_texture(
        "fixture",
        ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &img),
        TextureOptions::LINEAR,
    );
    let mut reader = Reader {
        photo: Some(texture),
        original: vec2(w as f32, h as f32),
        lines: text::regions(img).unwrap(),
        highlight: true,
        ..Default::default()
    };
    let expected = reader.lines[0].text.clone();
    let mut selected = String::new();
    for size in [vec2(860., 520.), vec2(1200., 420.)] {
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let left = columns(screen).0;
        let dst = fit(left, reader.original);
        let center = reader.lines[0]
            .bounding_box
            .exterior()
            .coords()
            .take(4)
            .map(|pt| vec2(pt.x as f32, pt.y as f32))
            .fold(Vec2::ZERO, |a, b| a + b)
            / 4.;
        let pos = dst.min + center / reader.original * dst.size();
        reader.zoom = 1.;
        reader.pan = Vec2::ZERO;
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(screen),
                events: vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0., 90.),
                        modifiers: Default::default(),
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default()
                    .show(ctx, |ui| reader.preview(ui, left, &mut selected, &expected));
            },
        );
        assert!(reader.zoom > 1.5);
        let pos = dst.center() + reader.pan + (pos - dst.center()) * reader.zoom;
        selected.clear();
        for pressed in [None, Some(true), Some(false)] {
            let mut events = vec![egui::Event::PointerMoved(pos)];
            if let Some(pressed) = pressed {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .show(ctx, |ui| reader.preview(ui, left, &mut selected, &expected));
                },
            );
        }
        println!("selected at {size:?}: {selected}");
        assert_eq!(selected, expected);
        let end = pos + vec2(35., 0.);
        for (point, down) in [(pos, Some(true)), (end, None), (end, Some(false))] {
            let mut events = vec![egui::Event::PointerMoved(point)];
            if let Some(pressed) = down {
                events.push(egui::Event::PointerButton {
                    pos: point,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .show(ctx, |ui| reader.preview(ui, left, &mut selected, &expected));
                },
            );
        }
        println!("partial: {selected:?}");
        assert!(
            !selected.trim().is_empty() && expected.contains(&selected) && selected != expected
        );
        let before = selected.clone();
        let zoom = reader.zoom;
        let anchor = left.center();
        let mut copied = Vec::new();
        for (point, button) in [
            (anchor, PointerButton::Secondary),
            (anchor + vec2(14., 14.), PointerButton::Primary),
        ] {
            for pressed in [None, Some(true), Some(false)] {
                let mut events = vec![egui::Event::PointerMoved(point)];
                if let Some(pressed) = pressed {
                    events.push(egui::Event::PointerButton {
                        pos: point,
                        button,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                let output = ctx.run(
                    RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default()
                            .show(ctx, |ui| reader.preview(ui, left, &mut selected, &expected));
                    },
                );
                for command in output.platform_output.commands {
                    if let egui::OutputCommand::CopyText(value) = command {
                        copied.push(value);
                    }
                }
            }
        }
        assert_eq!(reader.zoom, zoom);
        assert_eq!(selected, before);
        assert_eq!(copied, [before]);
    }
}

fn copy_item(ui: &mut Ui, label: &str, text: &str) -> bool {
    if ui
        .add_enabled(!text.is_empty(), Button::new(label))
        .clicked()
    {
        ui.ctx().copy_text(text.to_owned());
        ui.close_menu();
        return true;
    }
    false
}

#[test]
fn partial_copy() {
    let edges = [0., 0.125, 0.25, 0.5, 0.75, 1.];
    for (a, b) in [(0.25, 0.75), (0.75, 0.25)] {
        assert_eq!(
            partial("AB中文好", &edges, a, b),
            ("中文".into(), 0.25, 0.75)
        );
    }
    assert_eq!(partial("AB中文好", &edges, 0., 0.25).0, "AB");
}
