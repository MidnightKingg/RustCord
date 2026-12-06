//! Home → Nitro Home, Shop and Quests, drawn natively from Discord's own
//! endpoints (see `discord::commerce`). Buying and claiming still happen on
//! discord.com (payments and captchas), everything else is in-app.

use super::paint_avatar;
use crate::app::RustCord;
use crate::backend::Command;
use crate::features::StorePage;
use crate::style::{icon, icon_font, overlay, Theme};
use discord::commerce::{Quest, ShopProduct, Subscription};
use eframe::egui::{
    self, pos2, vec2, Align2, CentralPanel, Color32, FontId, Frame, Margin, Rect, Response, RichText, ScrollArea, Sense, Stroke,
    TopBottomPanel, Ui,
};

const BRAND: Color32 = Color32::from_rgb(0x58, 0x65, 0xf2);
const BRAND_HOVER: Color32 = Color32::from_rgb(0x47, 0x52, 0xc4);
const BRAND_TEXT: Color32 = Color32::from_rgb(0x94, 0x9c, 0xf7);
const NITRO_PINK: Color32 = Color32::from_rgb(0xff, 0x73, 0xfa);

fn strong(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(crate::style::BOLD.into()))
}

fn parse_time(s: &str) -> Option<chrono::DateTime<chrono::Local>> {
    chrono::DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&chrono::Local))
}

/// A rounded rect filled with a left → right gradient.
fn hgradient_rrect(painter: &egui::Painter, rect: Rect, r: f32, left: Color32, right: Color32) {
    let mut outline = Vec::new();
    egui::epaint::tessellator::path::rounded_rectangle(&mut outline, rect, egui::Rounding::same(r));
    let color = |x: f32| left.lerp_to_gamma(right, ((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0));
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), color(rect.center().x));
    for p in &outline {
        mesh.colored_vertex(*p, color(p.x));
    }
    let n = outline.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// A flat rounded button painted at `rect`.
fn button_at(ui: &mut Ui, rect: Rect, id: egui::Id, label: &str, fill: Color32, hover: Color32, fg: Color32) -> Response {
    let resp = ui.interact(rect, id, Sense::click());
    ui.painter().rect_filled(rect, 8.0, if resp.hovered() { hover } else { fill });
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, strong(14.0), fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Discord's Orb: a little faceted gem.
fn paint_orb(ui: &Ui, center: egui::Pos2, r: f32) {
    let p = ui.painter();
    p.circle_filled(center, r, Color32::from_rgb(0x8f, 0x96, 0xff));
    p.circle_filled(center - vec2(r * 0.15, r * 0.15), r * 0.72, Color32::from_rgb(0xb7, 0xbc, 0xff));
    let s = r * 0.42;
    let star = vec![center + vec2(0.0, -s), center + vec2(s * 0.3, -s * 0.3), center + vec2(s, 0.0), center + vec2(s * 0.3, s * 0.3), center + vec2(0.0, s), center + vec2(-s * 0.3, s * 0.3), center + vec2(-s, 0.0), center + vec2(-s * 0.3, -s * 0.3)];
    p.add(egui::Shape::convex_polygon(star, Color32::WHITE, Stroke::NONE));
}

/// The 48px page header: icon, title, bottom border. `right` draws on the right.
fn page_header(ui: &mut Ui, t: &Theme, id: &str, glyph: &str, title: &str, add: impl FnOnce(&mut Ui)) {
    TopBottomPanel::top(egui::Id::new(id))
        .exact_height(48.0)
        .frame(Frame::none().fill(t.bg_primary).inner_margin(Margin::symmetric(16.0, 0.0)))
        .show_inside(ui, |ui| {
            let full = ui.max_rect().expand2(vec2(16.0, 0.0));
            ui.painter().hline(full.x_range(), full.bottom() - 0.5, Stroke::new(1.0_f32, t.border_subtle));
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(glyph).font(icon_font(20.0)).color(t.text_muted));
                ui.label(RichText::new(title).font(strong(16.0)).color(t.header_primary));
                add(ui);
            });
        });
}

/// "◎ 320" chip (right-aligned in a header).
fn orbs_chip(ui: &mut Ui, t: &Theme, orbs: Option<u64>) {
    let Some(n) = orbs else { return };
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| orbs_pill(ui, t, n));
}

fn loading_or_error<T>(ui: &mut Ui, t: &Theme, state: &Option<Result<T, String>>, what: &str) -> bool {
    match state {
        None => {
            ui.add_space(80.0);
            ui.vertical_centered(|ui| {
                ui.spinner();
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Loading {what}…")).size(14.0).color(t.text_muted));
            });
            true
        }
        Some(Err(e)) => {
            ui.add_space(80.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(format!("Couldn't load {what}.")).font(strong(16.0)).color(t.header_primary));
                ui.add_space(4.0);
                ui.label(RichText::new(e).size(13.0).color(t.text_muted));
            });
            true
        }
        Some(Ok(_)) => false,
    }
}

enum StoreAction {
    Open(String),
    Enroll(discord::Id, Option<String>),
    Page(StorePage),
    ClaimedTab(bool),
    Retry(StorePage),
    /// Play a video quest in RustCord.
    Watch(discord::Id),
}

impl RustCord {
    fn apply_store_action(&mut self, action: Option<StoreAction>) {
        match action {
            Some(StoreAction::Open(url)) => self.ctx.open_url(egui::OpenUrl::new_tab(url)),
            Some(StoreAction::Enroll(quest, sealed)) => self.backend.send(Command::EnrollQuest { quest, sealed }),
            Some(StoreAction::Watch(id)) => self.watch_quest(id),
            Some(StoreAction::Page(p)) => self.open_store_page(p),
            Some(StoreAction::ClaimedTab(on)) => self.quests_claimed_tab = on,
            Some(StoreAction::Retry(p)) => {
                match p {
                    StorePage::Shop => self.shop = None,
                    StorePage::Nitro => self.nitro = None,
                    StorePage::Quests => self.quests = None,
                }
                self.open_store_page(p);
            }
            None => {}
        }
    }

    /// Start a video quest: accept it if needed, then play it here.
    fn watch_quest(&mut self, id: discord::Id) {
        let Some(Ok(list)) = &self.quests else { return };
        let Some(q) = list.quests.iter().find(|q| q.id == id) else { return };
        let Some((task, url)) = q.video() else { return };
        let size = task.assets.as_ref().and_then(|a| a.video_low_res.as_ref().or(a.video.as_ref())).map(|v| (v.width, v.height)).unwrap_or((1280, 720));
        let (target, done, enrolled, sealed) = (task.target as f64, q.progress_seconds(), q.enrolled(), q.traffic_metadata_sealed.clone());
        let title = q.config.messages.quest_name.clone();
        if !enrolled {
            self.backend.send(Command::EnrollQuest { quest: id, sealed });
        }
        // Resume where you left off (Discord counts from there).
        let start = if done + 2.0 < target { done } else { 0.0 };
        self.quest_video = Some(crate::quest_video::QuestVideo::start(&self.ctx, id, title, url, target, start, size));
    }

    /// The video quest player: the clip, how much is watched, and the
    /// progress reports to Discord.
    pub fn quest_video_ui(&mut self, ctx: &egui::Context) {
        // Dev aid: RUSTCORD_DEV_VIEW=quest-video plays the first video quest
        // without reporting anything to Discord.
        static DEV_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if self.quest_video.is_none() && crate::diagnostics::dev_var("RUSTCORD_DEV_VIEW").as_deref() == Ok("quest-video") {
            if let Some(Ok(list)) = &self.quests {
                let pick = list.quests.iter().find_map(|q| q.video().map(|(task, url)| (q.id, q.config.messages.quest_name.clone(), url, task.target as f64)));
                if let Some((id, title, url, target)) = pick.filter(|_| !DEV_STARTED.swap(true, std::sync::atomic::Ordering::Relaxed)) {
                    let mut v = crate::quest_video::QuestVideo::start(ctx, id, title, url, target, 0.0, (1280, 720));
                    v.report = false;
                    self.quest_video = Some(v);
                }
            }
        }
        let Some(v) = self.quest_video.as_mut() else { return };
        let t = self.theme.clone();
        let (position, loading, finished, error) = {
            let mut s = v.shared.lock().expect("quest video");
            if let Some(frame) = s.frame.take() {
                match &mut v.texture {
                    Some(tex) => tex.set(frame, egui::TextureOptions::LINEAR),
                    None => v.texture = Some(ctx.load_texture("quest-video", frame, egui::TextureOptions::LINEAR)),
                }
            }
            (s.position, s.loading, s.finished, s.error.clone())
        };
        // Report the watched time every few seconds, and the end.
        let (quest, target) = (v.quest, v.target);
        let mut report = None;
        if v.report && !v.completed && (position - v.reported >= 5.0 || (position >= target && v.reported < target)) {
            let at = position.min(target);
            v.reported = at;
            report = Some(at);
            if at >= target {
                v.completed = true;
            }
        }
        let completed = v.completed;
        let plain = v.plain;
        let title = v.title.clone();
        let (vw, vh) = v.size;
        let texture = v.texture.as_ref().map(|tx| (tx.id(), tx.size_vec2()));

        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("quest_video_bg")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(200));
        });
        let w = (screen.width() - 120.0).min(960.0);
        let h = w * vh.max(1) as f32 / vw.max(1) as f32;
        let h = h.min(screen.height() - 200.0);
        let w = w.min(h * vw.max(1) as f32 / vh.max(1) as f32);
        let area = egui::Area::new(egui::Id::new("quest_video")).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.ctx().move_to_top(ui.layer_id());
            Frame::none().fill(t.bg_secondary).rounding(12.0).stroke(Stroke::new(1.0_f32, t.border_subtle)).inner_margin(Margin::same(16.0)).show(ui, |ui| {
                ui.set_width(w);
                ui.horizontal(|ui| {
                    let heading = if plain { title.to_uppercase() } else { format!("{} QUEST", title.to_uppercase()) };
                    ui.label(RichText::new(heading).font(strong(13.0)).color(BRAND_TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new(icon::CLOSE).font(icon_font(12.0)).color(t.header_primary)).fill(overlay(0.12)).rounding(8.0)).on_hover_text(if plain { "Close" } else { "Close (progress so far is kept)" }).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(10.0);
                let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                ui.painter().rect_filled(rect, 8.0, Color32::BLACK);
                match (texture, &error) {
                    (_, Some(e)) => {
                        ui.painter().text(rect.center(), Align2::CENTER_CENTER, e, FontId::proportional(15.0), t.text_muted);
                    }
                    (Some((id, size)), None) => {
                        let scale = (rect.width() / size.x).min(rect.height() / size.y);
                        let img = Rect::from_center_size(rect.center(), size * scale);
                        ui.painter().image(id, img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    (None, None) => {
                        ui.put(Rect::from_center_size(rect.center(), vec2(32.0, 32.0)), egui::Spinner::new().size(32.0));
                        if loading {
                            ui.painter().text(rect.center() + vec2(0.0, 36.0), Align2::CENTER_CENTER, "Loading the video…", FontId::proportional(14.0), t.text_muted);
                        }
                    }
                }
                ui.add_space(12.0);
                // Watched / needed.
                let frac = (position / target.max(1.0)).clamp(0.0, 1.0) as f32;
                let (bar, _) = ui.allocate_exact_size(vec2(w, 6.0), Sense::hover());
                ui.painter().rect_filled(bar, 3.0, overlay(0.2));
                ui.painter().rect_filled(Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * frac, bar.bottom())), 3.0, BRAND);
                ui.add_space(8.0);
                let mmss = |s: f64| format!("{}:{:02}", s as u64 / 60, s as u64 % 60);
                let line = if plain {
                    format!("{} / {}  ·  Picture only, no sound yet", mmss(position.min(target)), mmss(target))
                } else if completed {
                    "Quest complete! Claim your reward from the Quests page.".to_string()
                } else if finished {
                    "The video ended before the quest's time; play it again to finish.".to_string()
                } else {
                    format!("Watched {} of {}  ·  Picture only, no sound yet", mmss(position.min(target)), mmss(target))
                };
                ui.label(RichText::new(line).size(14.0).color(if completed { Color32::from_rgb(0x23, 0xa5, 0x5a) } else { t.text_muted }));
            });
        });
        // Clicking off the player closes it (the progress so far is kept).
        close |= super::pressed_outside(ctx, area.response.rect);

        if let Some(at) = report {
            self.api("qv:progress", reqwest::Method::POST, format!("/quests/{quest}/video-progress"), Some(serde_json::json!({ "timestamp": at })));
            if at >= target {
                self.toast("Video quest complete! Claim the reward from Quests.", false);
                self.backend.send(Command::FetchQuests);
            }
        }
        if let Some(Err(e)) = self.api_take("qv:progress") {
            self.toast(format!("Discord didn't count that watch time: {e}"), true);
        }
        if finished && !completed && !plain {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        if close {
            // Count what was watched before leaving.
            if !completed && self.quest_video.as_ref().is_some_and(|v| v.report && position > v.reported + 1.0) {
                self.api("qv:progress", reqwest::Method::POST, format!("/quests/{quest}/video-progress"), Some(serde_json::json!({ "timestamp": position.min(target) })));
            }
            self.quest_video = None;
            if !plain {
                self.backend.send(Command::FetchQuests);
            }
        }
    }

    pub(crate) fn has_nitro(&self) -> bool {
        self.store.me.as_ref().and_then(|u| u.premium_type).is_some_and(|p| p > 0)
            || matches!(&self.nitro, Some(Ok(subs)) if subs.iter().any(|s| s.kind == 1 && s.status == 1))
    }

    // ---- Quests ---------------------------------------------------------------

    pub fn quests_ui(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        let mut action = None;
        let claimed_tab = self.quests_claimed_tab;
        page_header(ui, &t, "quests_header", icon::QUESTS, "Quests", |ui| {
            ui.add_space(16.0);
            for (label, on) in [("All Quests", false), ("Claimed Quests", true)] {
                let selected = claimed_tab == on;
                let g = ui.painter().layout_no_wrap(label.into(), FontId::proportional(16.0), Color32::PLACEHOLDER);
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 8.0, 48.0), Sense::click());
                let fg = if selected || resp.hovered() { t.header_primary } else { t.interactive_normal };
                ui.painter().galley(pos2(r.left() + 4.0, r.center().y - g.size().y / 2.0), g, fg);
                if selected {
                    ui.painter().rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - 2.0), r.right_bottom()), 1.0, t.header_primary);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    action = Some(StoreAction::ClaimedTab(on));
                }
                ui.add_space(12.0);
            }
            orbs_chip(ui, &t, self.orbs);
        });

        let side = ((ui.available_width() - 1260.0) / 2.0).max(24.0);
        CentralPanel::default().frame(Frame::none().fill(t.bg_primary).inner_margin(Margin::symmetric(side, 0.0))).show_inside(ui, |ui| {
            if loading_or_error(ui, &t, &self.quests, "Quests") {
                if matches!(self.quests, Some(Err(_))) && ui.button("Try again").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    action = Some(StoreAction::Retry(StorePage::Quests));
                }
                return;
            }
            let Some(Ok(list)) = &self.quests else { return };
            let now = chrono::Local::now();
            let mut quests: Vec<&Quest> = list
                .quests
                .iter()
                .filter(|q| {
                    if claimed_tab {
                        q.claimed()
                    } else {
                        !q.claimed() && parse_time(&q.config.expires_at).map_or(true, |e| e > now) && parse_time(&q.config.starts_at).map_or(true, |s| s <= now)
                    }
                })
                .collect();
            // Ones you've started first, like Discord's "Suggested".
            quests.sort_by_key(|q| (!(q.enrolled() && !q.completed()), q.completed()));
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(20.0);
                if !claimed_tab {
                    if let Some(a) = orbs_banner(ui) {
                        action = Some(a);
                    }
                    ui.add_space(28.0);
                }
                let title = if claimed_tab { format!("Claimed Quests – {}", quests.len()) } else { "Available Quests".to_string() };
                ui.label(RichText::new(title).font(strong(20.0)).color(t.header_primary));
                ui.add_space(16.0);
                if quests.is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        let msg = if claimed_tab { "Quests you claim will show up here." } else { "No quests right now. Check back soon!" };
                        ui.label(RichText::new(msg).size(15.0).color(t.text_muted));
                    });
                    return;
                }
                // Discord: up to three in a row, 24 px apart.
                let gap = 24.0;
                let w = ui.available_width();
                let cols = ((w + gap) / (340.0 + gap)).floor().clamp(1.0, 3.0) as usize;
                let tile_w = ((w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                let nitro = self.has_nitro();
                for row in quests.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for q in row {
                            if let Some(a) = quest_tile(ui, &t, q, tile_w, nitro) {
                                action = Some(a);
                            }
                        }
                    });
                    ui.add_space(gap);
                }
                ui.add_space(16.0);
            });
        });
        self.apply_store_action(action);
    }

    // ---- Shop -----------------------------------------------------------------

    /// The Shop as Discord's (2026-12-05, side by side): its bar (Featured,
    /// Browse, Orbs Shop, the current collection; Search; your Orbs), and a
    /// centred column of cards four to a row. Featured: each collection's
    /// banner, a row of it and "Shop All …"; Browse: everything, with
    /// Discord's Item Type filter; Orbs Shop: what Orbs buy. (Discord's Game
    /// Shops and Game Servers aren't here.)
    pub fn shop_ui(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        let mut action = None;
        let view_id = egui::Id::new("shop_view");
        let mut view: ShopView = ui.data(|d| d.get_temp(view_id)).unwrap_or_default();
        let event = match &self.shop {
            Some(Ok(s)) => s.categories.first().map(|c| c.name.clone()),
            _ => None,
        };
        let orbs = self.orbs;
        page_header(ui, &t, "shop_header", icon::SHOP, "", |ui| {
            ui.add_space(12.0);
            let mut tabs = vec![(0u8, "Featured".to_string()), (1, "Browse".to_string()), (2, "Orbs Shop".to_string())];
            if let Some(e) = &event {
                tabs.push((3, e.clone()));
            }
            for (tab, label) in tabs {
                let on = view.search.trim().is_empty() && view.tab == tab && (tab != 3 || view.collection == 0);
                let g = ui.painter().layout_no_wrap(label, crate::style::medium(15.0), Color32::PLACEHOLDER);
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 8.0, 48.0), Sense::click());
                let fg = if on || resp.hovered() { t.header_primary } else { t.interactive_normal };
                ui.painter().galley(pos2(r.left() + 4.0, r.center().y - g.size().y / 2.0), g, fg);
                if on {
                    ui.painter().rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - 2.0), r.right_bottom()), 1.0, t.header_primary);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    (view.tab, view.collection) = (tab, 0);
                    view.search.clear();
                }
                ui.add_space(16.0);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(n) = orbs {
                    orbs_pill(ui, &t, n);
                }
                ui.add_space(8.0);
                let (field, _) = ui.allocate_exact_size(vec2(256.0, 32.0), Sense::hover());
                ui.painter().rect(field, 8.0, Color32::from_black_alpha(60), Stroke::new(1.0_f32, overlay(0.16)));
                ui.painter().text(pos2(field.left() + 16.0, field.center().y), Align2::CENTER_CENTER, icon::SEARCH, icon_font(14.0), t.interactive_normal);
                let edit = egui::TextEdit::singleline(&mut view.search)
                    .frame(false)
                    .margin(Margin::symmetric(0.0, 0.0))
                    .hint_text(RichText::new("Search the Shop").color(t.text_muted))
                    .font(FontId::proportional(14.0))
                    .text_color(t.text_normal)
                    .vertical_align(egui::Align::Center);
                ui.put(Rect::from_min_max(pos2(field.left() + 32.0, field.top() + 1.0), pos2(field.right() - 8.0, field.bottom() - 1.0)), edit);
            });
        });

        let me = self.store.me.clone().unwrap_or_default();
        let nitro = self.has_nitro();
        let side = ((ui.available_width() - 1080.0) / 2.0).max(24.0);
        CentralPanel::default().frame(Frame::none().fill(t.bg_primary).inner_margin(Margin::symmetric(side, 0.0))).show_inside(ui, |ui| {
            if loading_or_error(ui, &t, &self.shop, "the Shop") {
                if matches!(self.shop, Some(Err(_))) && ui.button("Try again").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    action = Some(StoreAction::Retry(StorePage::Shop));
                }
                return;
            }
            let Some(Ok(shop)) = &self.shop else { return };
            // Every product once (collections share some).
            let mut seen = std::collections::HashSet::new();
            let all: Vec<&ShopProduct> = shop.categories.iter().flat_map(|c| c.products.iter()).filter(|p| seen.insert(p.sku_id)).collect();
            let query = view.search.trim().to_lowercase();
            ScrollArea::vertical().id_salt(("shop_page", view.tab, view.collection)).auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(24.0);
                let w = ui.available_width();
                if !query.is_empty() {
                    shop_heading(ui, &t, &format!("Results for “{query}”", query = view.search.trim()));
                    let found: Vec<&ShopProduct> = all.iter().copied().filter(|p| p.name.to_lowercase().contains(&query)).collect();
                    if found.is_empty() {
                        ui.label(RichText::new("Nothing in the Shop matches that.").size(15.0).color(t.text_muted));
                    }
                    action = product_grid(ui, &t, &found, w, &me, nitro).or(action.take());
                    return;
                }
                match view.tab {
                    // Featured: each collection's banner, a row of it, and Shop All.
                    0 => {
                        for (ci, cat) in shop.categories.iter().enumerate() {
                            if collection_banner(ui, &t, cat, w) {
                                (view.tab, view.collection) = (3, ci);
                            }
                            ui.add_space(24.0);
                            let (row, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                            ui.painter().text(pos2(row.left(), row.center().y), Align2::LEFT_CENTER, &cat.name, strong(20.0), t.header_primary);
                            let label = format!("Shop All {name}", name = cat.name);
                            let g = ui.painter().layout_no_wrap(label, crate::style::medium(14.0), t.header_primary);
                            let b = Rect::from_min_size(pos2(row.right() - g.size().x - 32.0, row.top()), vec2(g.size().x + 32.0, 40.0));
                            let br = ui.interact(b, egui::Id::new(("shop_all", ci)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                            ui.painter().rect_filled(b, 8.0, if br.hovered() { overlay(0.16) } else { overlay(0.1) });
                            ui.painter().galley(pos2(b.left() + 16.0, b.center().y - g.size().y / 2.0), g, t.header_primary);
                            if br.clicked() {
                                (view.tab, view.collection) = (3, ci);
                            }
                            ui.add_space(16.0);
                            let (cols, _) = shop_cols(w);
                            let first: Vec<&ShopProduct> = cat.products.iter().take(cols).collect();
                            action = product_grid(ui, &t, &first, w, &me, nitro).or(action.take());
                            ui.add_space(32.0);
                        }
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("There's so much more").font(strong(16.0)).color(t.header_primary));
                            ui.add_space(16.0);
                            let all = egui::Button::new(RichText::new("Shop All").font(crate::style::medium(15.0)).color(Color32::WHITE)).fill(BRAND).rounding(8.0).min_size(vec2(320.0, 40.0));
                            if ui.add(all).clicked() {
                                view.tab = 1;
                            }
                        });
                    }
                    // Browse: everything, with Discord's Item Type and Orbs Eligible filters on the right.
                    1 => {
                        let filters_w = 220.0;
                        let grid_w = (w - filters_w - 24.0).max(200.0);
                        let kinds = [(0, "Avatar Decorations"), (2, "Nameplates"), (1, "Profile Effects"), (3, "Profile Frames"), (1000, "Bundles")];
                        let any_kind = view.kinds.iter().any(|k| *k);
                        let shown: Vec<&ShopProduct> = all
                            .iter()
                            .copied()
                            .filter(|p| !any_kind || kinds.iter().zip(view.kinds).any(|((k, _), on)| on && p.kind == *k))
                            .filter(|p| !view.orbs_only || orb_price(p).is_some())
                            .collect();
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(grid_w);
                                action = product_grid(ui, &t, &shown, grid_w, &me, nitro).or(action.take());
                            });
                            ui.add_space(24.0);
                            ui.vertical(|ui| {
                                ui.set_width(filters_w);
                                ui.label(RichText::new("Item Type").font(strong(15.0)).color(t.header_primary));
                                ui.add_space(6.0);
                                for (i, (_, label)) in kinds.iter().enumerate() {
                                    ui.checkbox(&mut view.kinds[i], RichText::new(*label).size(15.0).color(t.text_normal));
                                }
                                ui.add_space(14.0);
                                ui.label(RichText::new("Show Only").font(strong(15.0)).color(t.header_primary));
                                ui.add_space(6.0);
                                ui.checkbox(&mut view.orbs_only, RichText::new("Orbs Eligible").size(15.0).color(t.text_normal));
                            });
                        });
                    }
                    // Orbs Shop: Discord's "Introducing Discord Orbs", and what Orbs buy.
                    2 => {
                        let (hero, _) = ui.allocate_exact_size(vec2(w, 260.0), Sense::hover());
                        ui.painter().text(pos2(hero.left(), hero.top() + 70.0), Align2::LEFT_CENTER, "Introducing Discord Orbs", strong(36.0), Color32::WHITE);
                        ui.painter().text(pos2(hero.left(), hero.top() + 114.0), Align2::LEFT_CENTER, "Reward Your Play. Earn through Quests. Spend in the Shop.", FontId::proportional(16.0), t.text_normal);
                        paint_orb(ui, pos2(hero.right() - 250.0, hero.center().y), 86.0);
                        let b = Rect::from_min_size(pos2(hero.right() - 160.0, hero.top() + 50.0), vec2(160.0, 40.0));
                        let br = ui.interact(b, egui::Id::new("shop_quest_home"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        ui.painter().rect_filled(b, 8.0, if br.hovered() { Color32::from_gray(230) } else { Color32::WHITE });
                        ui.painter().text(b.center(), Align2::CENTER_CENTER, "Go to Quest Home", crate::style::medium(15.0), Color32::BLACK);
                        if br.clicked() {
                            action = Some(StoreAction::Page(StorePage::Quests));
                        }
                        let for_orbs: Vec<&ShopProduct> = all.iter().copied().filter(|p| orb_price(p).is_some()).collect();
                        if for_orbs.is_empty() {
                            ui.label(RichText::new("Nothing in the Shop takes Orbs right now.").size(15.0).color(t.text_muted));
                        }
                        action = product_grid(ui, &t, &for_orbs, w, &me, nitro).or(action.take());
                    }
                    // A collection: "Shop All / name", its banner, all of it.
                    _ => {
                        let Some(cat) = shop.categories.get(view.collection) else { return };
                        ui.horizontal(|ui| {
                            if ui.link(RichText::new("Shop All").size(15.0).color(t.text_muted)).clicked() {
                                view.tab = 1;
                            }
                            ui.label(RichText::new(format!("/  {}", cat.name)).size(15.0).color(t.header_primary));
                        });
                        ui.add_space(12.0);
                        collection_banner(ui, &t, cat, w);
                        ui.add_space(24.0);
                        let list: Vec<&ShopProduct> = cat.products.iter().collect();
                        action = product_grid(ui, &t, &list, w, &me, nitro).or(action.take());
                    }
                }
                ui.add_space(32.0);
            });
        });
        ui.data_mut(|d| d.insert_temp(view_id, view));
        self.apply_store_action(action);
    }

        // ---- Nitro Home -------------------------------------------------------------

    /// Nitro Home as Discord's (2026-12-05, side by side): its purple page,
    /// the NITRO wordmark and Gift Nitro, "GOOD EVENING," over your styled
    /// name; EXPLORE WHAT'S NEW (your Nitro reward, Orbs, Display Name Styles,
    /// uploads), CHECK OUT THESE NITRO FAVORITES with its tabs, and Gift
    /// Nitro. (Discord's artwork and partner rewards aren't here: RustCord
    /// draws its own pictures.)
    pub fn nitro_ui(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        let mut action = None;
        let me = self.store.me.clone().unwrap_or_default();
        let my_id = self.store.me_id();
        if let Some(id) = my_id {
            self.want_profile(id, None);
        }
        let tenure = my_id.and_then(|id| self.profiles.get(&(id, None))).and_then(|r| r.as_ref().ok()).and_then(tenure_of);
        let subscribed = self.has_nitro();
        let page = ui.max_rect();
        nitro_backdrop(ui.painter(), page);

        // The bar: Discord's NITRO wordmark, and Gift Nitro.
        let (bar, _) = ui.allocate_exact_size(vec2(page.width(), 48.0), Sense::hover());
        ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0_f32, overlay(0.12)));
        ui.painter().text(pos2(bar.left() + 28.0, bar.center().y), Align2::CENTER_CENTER, icon::NITRO, icon_font(20.0), Color32::WHITE);
        ui.painter().text(pos2(bar.left() + 44.0, bar.center().y), Align2::LEFT_CENTER, "NITRO", ginto_black(16.0), Color32::WHITE);
        let gift = Rect::from_min_size(pos2(bar.right() - 16.0 - 108.0, bar.center().y - 16.0), vec2(108.0, 32.0));
        if dark_button(ui, gift, "nitro_gift_top", Some(icon::GIFT), "Gift Nitro").on_hover_text("Opens on discord.com").clicked() {
            action = Some(StoreAction::Open("https://discord.com/nitro".into()));
        }

        let fav_id = egui::Id::new("nitro_favorites_tab");
        let mut fav_tab: usize = ui.data(|d| d.get_temp(fav_id)).unwrap_or(0);
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let col = (ui.available_width() - 64.0).min(1200.0);
            let left = ui.max_rect().left() + (ui.available_width() - col) / 2.0;
            ui.add_space(72.0);
            // "GOOD EVENING," and you.
            let hour = chrono::Timelike::hour(&chrono::Local::now());
            let greeting = match hour {
                5..=11 => "GOOD MORNING,",
                12..=17 => "GOOD AFTERNOON,",
                _ => "GOOD EVENING,",
            };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
            ui.painter().text(pos2(left, r.center().y), Align2::LEFT_CENTER, greeting, ginto_black(34.0), Color32::WHITE);
            ui.add_space(10.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
            let av = Rect::from_min_size(pos2(left + 5.0, r.center().y - 24.0), vec2(48.0, 48.0));
            paint_avatar(ui, av, Some(super::avatar_uri(&me, 96, true)), me.display_name());
            if let Some(deco) = super::decoration_uri(&me, true) {
                egui::Image::new(deco).paint_at(ui, av.expand(6.0));
            }
            super::paint_styled_name(ui.painter(), pos2(av.right() + 16.0, r.center().y), Align2::LEFT_CENTER, me.display_name(), FontId::proportional(40.0), &me, Color32::WHITE);
            ui.add_space(40.0);
            if !subscribed {
                ui.horizontal(|ui| {
                    ui.add_space(left - ui.max_rect().left());
                    if let Some(a) = subscription_card(ui, None, col.min(760.0)) {
                        action = Some(a);
                    }
                });
                ui.add_space(40.0);
            }

            // EXPLORE WHAT'S NEW.
            nitro_heading(ui, left, "EXPLORE WHAT'S NEW");
            let mut cards: Vec<Explore> = Vec::new();
            if let Some(tn) = &tenure {
                cards.push(Explore::Reward(tn.clone()));
            }
            cards.extend([Explore::Orbs, Explore::NameStyles, Explore::Uploads]);
            let card_w = ((col - 48.0) / 3.0).floor();
            for row in cards.chunks(3) {
                let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 380.0), Sense::hover());
                for (i, c) in row.iter().enumerate() {
                    let rect = Rect::from_min_size(pos2(left + i as f32 * (card_w + 24.0), line.top()), vec2(card_w, 380.0));
                    if explore_card(ui, &t, rect, c, &me).clicked() && matches!(c, Explore::Orbs) {
                        action = Some(StoreAction::Page(StorePage::Quests));
                    }
                }
                ui.add_space(24.0);
            }

            // CHECK OUT THESE NITRO FAVORITES, by Discord's tabs.
            ui.add_space(48.0);
            nitro_heading(ui, left, "CHECK OUT THESE NITRO FAVORITES");
            let (chips, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
            let mut x = left;
            for (i, (label, _)) in FAVORITES.iter().enumerate() {
                let g = ui.painter().layout_no_wrap(label.to_string(), crate::style::medium(15.0), Color32::WHITE);
                let r = Rect::from_min_size(pos2(x, chips.top()), vec2(g.size().x + 24.0, 34.0));
                let resp = ui.interact(r, egui::Id::new(("nitro_fav", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                let on = i == fav_tab;
                ui.painter().rect(r, 17.0, if on || resp.hovered() { overlay(0.12) } else { overlay(0.08) }, if on { Stroke::new(1.0_f32, BRAND_TEXT) } else { Stroke::NONE });
                ui.painter().galley(pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
                if resp.clicked() {
                    fav_tab = i;
                }
                x = r.right() + 16.0;
            }
            ui.add_space(40.0);
            let fav_w = ((col - 72.0) / 4.0).floor();
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 380.0), Sense::hover());
            for (i, perk) in FAVORITES[fav_tab].1.iter().enumerate() {
                let rect = Rect::from_min_size(pos2(left + i as f32 * (fav_w + 24.0), line.top()), vec2(fav_w, 380.0));
                art_card(ui, &t, rect, None, perk.title, perk.text, |ui, r| glyph_art(ui.painter(), r, perk.glyph));
            }

            // Gift Nitro.
            ui.add_space(96.0);
            let (panel, _) = ui.allocate_exact_size(vec2(ui.available_width(), 455.0), Sense::hover());
            let panel = Rect::from_min_size(pos2(left, panel.top()), vec2(col, 455.0));
            ui.painter().rect(panel, 16.0, Color32::from_rgb(0x1b, 0x1a, 0x21), Stroke::new(1.0_f32, overlay(0.06)));
            let x = panel.left() + 36.0;
            ui.painter().text(pos2(x, panel.top() + 170.0), Align2::LEFT_CENTER, "Gift Nitro", strong(32.0), Color32::WHITE);
            let text = ui.painter().layout("Gift someone Nitro to give them access to profile customization, emoji, and superpowered chat features.".to_string(), FontId::proportional(16.0), Color32::WHITE, 540.0);
            ui.painter().galley(pos2(x, panel.top() + 200.0), text, Color32::WHITE);
            let b = Rect::from_min_size(pos2(x, panel.top() + 265.0), vec2(120.0, 40.0));
            if dark_button(ui, b, "nitro_gift_panel", Some(icon::GIFT), "Gift Nitro").on_hover_text("Opens on discord.com").clicked() {
                action = Some(StoreAction::Open("https://discord.com/nitro".into()));
            }
            glyph_art(ui.painter(), Rect::from_min_max(pos2(panel.center().x + 60.0, panel.top() + 60.0), pos2(panel.right() - 60.0, panel.bottom() - 60.0)), icon::GIFT);
            ui.add_space(64.0);
        });
        ui.data_mut(|d| d.insert_temp(fav_id, fav_tab));
        self.apply_store_action(action);
    }
}

/// Discord's display face for Nitro's headings: Ginto Nord Black Italic.
fn ginto_black(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(crate::style::GINTO_BLACK_ITALIC.into()))
}

/// Nitro's page behind everything: pink in the top-left corner, deep purple
/// along the top, near black lower down (Discord's colours, sampled).
fn nitro_backdrop(p: &egui::Painter, page: Rect) {
    p.rect_filled(page, 0.0, Color32::from_rgb(0x14, 0x14, 0x16));
    let rows = [page.top(), page.top() + 300.0, (page.top() + 800.0).min(page.bottom())];
    let cols = [page.left(), page.center().x, page.right()];
    let colors = [
        [Color32::from_rgb(0xbd, 0x3d, 0xb0), Color32::from_rgb(0x18, 0x16, 0x4e), Color32::from_rgb(0x08, 0x08, 0x09)],
        [Color32::from_rgb(0x1b, 0x17, 0x4f), Color32::from_rgb(0x16, 0x15, 0x3d), Color32::from_rgb(0x12, 0x12, 0x14)],
        [Color32::from_rgb(0x14, 0x14, 0x16); 3],
    ];
    let mut mesh = egui::Mesh::default();
    for (r, y) in rows.iter().enumerate() {
        for (c, x) in cols.iter().enumerate() {
            mesh.colored_vertex(pos2(*x, *y), colors[r][c]);
        }
    }
    for r in 0..2u32 {
        for c in 0..2u32 {
            let i = r * 3 + c;
            mesh.add_triangle(i, i + 1, i + 3);
            mesh.add_triangle(i + 1, i + 3, i + 4);
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

/// A heading in Nitro's face, from `left`.
fn nitro_heading(ui: &mut Ui, left: f32, text: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    ui.painter().text(pos2(left, r.center().y), Align2::LEFT_CENTER, text, ginto_black(28.0), Color32::WHITE);
    ui.add_space(20.0);
}

/// Discord's dark button on the Nitro page (Gift Nitro).
fn dark_button(ui: &mut Ui, r: Rect, id: &str, glyph: Option<&str>, label: &str) -> egui::Response {
    let resp = ui.interact(r, egui::Id::new(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(r, 8.0, if resp.hovered() { Color32::from_rgb(0x26, 0x26, 0x2e) } else { Color32::from_rgb(0x1c, 0x1c, 0x22) });
    let g = ui.painter().layout_no_wrap(label.to_string(), crate::style::medium(14.0), Color32::WHITE);
    let w = g.size().x + if glyph.is_some() { 20.0 } else { 0.0 };
    let mut x = r.center().x - w / 2.0;
    if let Some(gl) = glyph {
        ui.painter().text(pos2(x + 7.0, r.center().y), Align2::CENTER_CENTER, gl, icon_font(14.0), Color32::WHITE);
        x += 20.0;
    }
    ui.painter().galley(pos2(x, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
    resp
}

/// RustCord's picture for a card: `glyph` large in a soft pink glow.
fn glyph_art(p: &egui::Painter, r: Rect, glyph: &str) {
    let s = r.width().min(r.height());
    p.circle_filled(r.center(), s * 0.36, NITRO_PINK.gamma_multiply(0.14));
    p.circle_filled(r.center(), s * 0.26, NITRO_PINK.gamma_multiply(0.12));
    p.text(r.center(), Align2::CENTER_CENTER, glyph, icon_font(s * 0.34), Color32::WHITE);
}

/// Your Nitro reward, from your profile's badge: its tier ("Nitro
/// Emerald"), picture, since when ("2/4/23"), how long ("3 Years"), and how
/// far into the next year (or month).
#[derive(Clone)]
struct Tenure {
    tier: &'static str,
    badge: String,
    since: String,
    length: String,
    progress: f32,
}

fn tenure_of(p: &discord::model::UserProfile) -> Option<Tenure> {
    let badge = p.badges.iter().find(|b| b.id.starts_with("premium_tenure_"))?;
    let tier = super::profile::nitro_tier(&badge.id)?;
    let since = p.premium_since.as_deref().and_then(parse_time)?;
    let days = (chrono::Local::now() - since).num_days().max(0) as f64;
    let months = (days / 30.44) as i64;
    let years = months / 12;
    let (length, progress) = if years >= 1 {
        let n = if years == 1 { "1 Year".to_string() } else { format!("{n} Years", n = years) };
        (n, ((days - years as f64 * 365.25) / 365.25) as f32)
    } else {
        let n = if months == 1 { "1 Month".to_string() } else { format!("{n} Months", n = months) };
        (n, ((days % 30.44) / 30.44) as f32)
    };
    Some(Tenure { tier, badge: format!("https://cdn.discordapp.com/badge-icons/{}.png", badge.icon), since: since.format("%-m/%-d/%y").to_string(), length, progress: progress.clamp(0.0, 1.0) })
}

/// The cards under EXPLORE WHAT'S NEW.
enum Explore {
    Reward(Tenure),
    Orbs,
    NameStyles,
    Uploads,
}

/// Discord's big Nitro card: a picture up top, maybe a pill ("REWARD",
/// "NEW"), the title and a line under it.
fn art_card(ui: &mut Ui, t: &Theme, rect: Rect, pill: Option<&str>, title: &str, text: &str, art: impl FnOnce(&Ui, Rect)) -> egui::Response {
    let resp = ui.interact(rect, egui::Id::new(("nitro_card", title)), Sense::click());
    let bg = if resp.hovered() { Color32::from_rgb(0x1e, 0x1e, 0x22) } else { Color32::from_rgb(0x19, 0x19, 0x1b) };
    ui.painter().rect(rect, 12.0, bg, Stroke::new(1.0_f32, overlay(0.06)));
    art(ui, Rect::from_min_max(rect.min + vec2(24.0, 40.0), pos2(rect.right() - 24.0, rect.bottom() - 120.0)));
    if let Some(p) = pill {
        let g = ui.painter().layout_no_wrap(p.to_string(), strong(11.0), Color32::BLACK);
        let r = Rect::from_min_size(rect.min + vec2(24.0, 24.0), g.size() + vec2(14.0, 6.0));
        ui.painter().rect_filled(r, 10.0, Color32::WHITE);
        ui.painter().galley(r.min + vec2(7.0, 3.0), g, Color32::BLACK);
    }
    let clip = ui.painter().with_clip_rect(rect.shrink(16.0));
    clip.text(pos2(rect.left() + 20.0, rect.bottom() - 54.0), Align2::LEFT_CENTER, title, strong(20.0), Color32::WHITE);
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), FontId::proportional(14.0), t.text_normal);
    job.wrap.max_width = rect.width() - 40.0;
    job.wrap.max_rows = 1;
    let g = ui.painter().layout_job(job);
    ui.painter().galley(pos2(rect.left() + 20.0, rect.bottom() - 38.0), g, t.text_normal);
    resp
}

/// One EXPLORE WHAT'S NEW card.
fn explore_card(ui: &mut Ui, t: &Theme, rect: Rect, c: &Explore, me: &discord::model::User) -> egui::Response {
    match c {
        Explore::Reward(tn) => {
            let resp = ui.interact(rect, egui::Id::new("nitro_reward"), Sense::hover());
            ui.painter().rect(rect, 12.0, Color32::from_rgb(0x19, 0x19, 0x1b), Stroke::new(1.0_f32, overlay(0.06)));
            egui::Image::new(tn.badge.clone()).paint_at(ui, Rect::from_center_size(pos2(rect.center().x, rect.top() + 150.0), vec2(176.0, 176.0)));
            let g = ui.painter().layout_no_wrap("REWARD".to_string(), strong(11.0), Color32::BLACK);
            let pill = Rect::from_min_size(rect.min + vec2(24.0, 24.0), g.size() + vec2(14.0, 6.0));
            ui.painter().rect_filled(pill, 10.0, Color32::WHITE);
            ui.painter().galley(pill.min + vec2(7.0, 3.0), g, Color32::BLACK);
            let x = rect.left() + 20.0;
            ui.painter().text(pos2(x, rect.bottom() - 96.0), Align2::LEFT_CENTER, format!("Subscriber since {date}", date = tn.since), FontId::proportional(14.0), t.text_muted);
            ui.painter().text(pos2(x, rect.bottom() - 70.0), Align2::LEFT_CENTER, tn.tier, strong(20.0), Color32::WHITE);
            ui.painter().text(pos2(x, rect.bottom() - 45.0), Align2::LEFT_CENTER, &tn.length, FontId::proportional(14.0), Color32::WHITE);
            let track = Rect::from_min_max(pos2(x, rect.bottom() - 26.0), pos2(rect.right() - 20.0, rect.bottom() - 22.0));
            ui.painter().rect_filled(track, 2.0, overlay(0.12));
            ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(track.left() + track.width() * tn.progress, track.bottom())), 2.0, Color32::from_rgb(0x5b, 0x69, 0xe1));
            resp
        }
        Explore::Orbs => art_card(ui, t, rect, None, "Win more Orbs with Nitro", "Now your Quest wins become mega wins with 1.2x Orbs.", |ui, r| {
            paint_orb(ui, r.center() + vec2(-90.0, -16.0), 30.0);
            paint_orb(ui, r.center() + vec2(90.0, -16.0), 30.0);
            paint_orb(ui, r.center() + vec2(0.0, 14.0), 44.0);
        })
        .on_hover_cursor(egui::CursorIcon::PointingHand),
        Explore::NameStyles => art_card(ui, t, rect, None, "Display Name Styles", "Mix and match styles to create an unforgettable display name.", |ui, r| {
            let card = Rect::from_center_size(r.center(), vec2(r.width().min(260.0), 110.0));
            ui.painter().rect_filled(card, 14.0, Color32::from_rgb(0x58, 0x65, 0xf2).gamma_multiply(0.35));
            super::paint_styled_name(ui.painter(), card.center(), Align2::CENTER_CENTER, me.display_name(), FontId::proportional(34.0), me, Color32::WHITE);
        }),
        Explore::Uploads => art_card(ui, t, rect, None, "1GB Uploads", "Your upload limit just jumped to 1GB.", |ui, r| glyph_art(ui.painter(), r, "\u{E898}")),
    }
}

/// A perk under CHECK OUT THESE NITRO FAVORITES.
struct Perk {
    glyph: &'static str,
    title: &'static str,
    text: &'static str,
}

const BOOSTS: Perk = Perk { glyph: icon::BOOST, title: "2 Server Boosts + 30% off", text: "Support the servers you love with 2 Boosts and 30% off more." };
const PROFILE: Perk = Perk { glyph: icon::USER_CIRCLE, title: "Customize your profile", text: "Explore all the ways to personalize your profile." };
const STREAMING: Perk = Perk { glyph: "\u{E714}", title: "HD streaming", text: "Share every clutch moment in up to 4K and 60fps." };
const THEMES: Perk = Perk { glyph: "\u{E790}", title: "Color Themes", text: "Create your perfect theme, or choose one of ours." };
const NAME_STYLES: Perk = Perk { glyph: icon::EDIT, title: "Display Name Styles", text: "Mix and match styles to create an unforgettable display name." };
const EMOJI: Perk = Perk { glyph: "\u{E76E}", title: "Custom Emoji Anywhere", text: "Use custom and animated emoji in every server and DM." };
const UPLOADS: Perk = Perk { glyph: "\u{E898}", title: "1GB Uploads", text: "Share files up to 1GB." };
const MESSAGES: Perk = Perk { glyph: "\u{E8BD}", title: "Longer Messages", text: "Send messages up to 4,000 characters." };
const REACTIONS: Perk = Perk { glyph: "\u{E734}", title: "Super Reactions", text: "Unlimited Super Reactions with burst animations." };
const SHOP: Perk = Perk { glyph: "\u{E7FC}", title: "Shop Discounts & Bonus Orbs", text: "Member prices in the Shop and extra Orbs from Quests." };

/// Discord's tabs over the favourites, and what each shows.
const FAVORITES: [(&str, [Perk; 4]); 4] = [
    ("Best of Nitro", [BOOSTS, PROFILE, STREAMING, THEMES]),
    ("Appearance & Style", [PROFILE, THEMES, NAME_STYLES, EMOJI]),
    ("Discord Upgrades", [UPLOADS, MESSAGES, STREAMING, REACTIONS]),
    ("VIP Extras", [BOOSTS, SHOP, REACTIONS, EMOJI]),
];

/// Nitro plan names by plan ID.
fn plan_name(plan: u64) -> &'static str {
    match plan {
        511651880837840896 => "Nitro Monthly",
        511651885459963904 => "Nitro Yearly",
        511651871736201216 => "Nitro Classic Monthly",
        511651876987469824 => "Nitro Classic Yearly",
        978380692553465866 => "Nitro Basic Monthly",
        1024422698568122368 => "Nitro Basic Yearly",
        _ => "Nitro",
    }
}

fn subscription_card(ui: &mut Ui, sub: Option<&Subscription>, w: f32) -> Option<StoreAction> {
    let mut action = None;
    let (rect, _) = ui.allocate_exact_size(vec2(w, 120.0), Sense::hover());
    // Nitro's purple → pink.
    hgradient_rrect(ui.painter(), rect, 12.0, Color32::from_rgb(0x53, 0x3a, 0xb5), Color32::from_rgb(0xb4, 0x3a, 0xa8));
    let x = rect.left() + 24.0;
    match sub {
        Some(s) => {
            let plan = s.items.first().map_or("Nitro", |i| plan_name(i.plan_id.0));
            ui.painter().text(pos2(x, rect.top() + 32.0), Align2::LEFT_CENTER, plan, strong(22.0), Color32::WHITE);
            let end = s.current_period_end.as_deref().and_then(parse_time).map(|d| d.format("%-d %B %Y").to_string());
            let line = match (s.canceled_at.is_some() || s.status == 3, end) {
                (true, Some(d)) => format!("Ends on {d}"),
                (false, Some(d)) => format!("Renews on {d}"),
                _ => "Active".into(),
            };
            ui.painter().text(pos2(x, rect.top() + 62.0), Align2::LEFT_CENTER, line, FontId::proportional(15.0), crate::style::rgba(255, 255, 255, 230));
            if let Some(since) = s.created_at.as_deref().and_then(parse_time) {
                ui.painter().text(pos2(x, rect.top() + 86.0), Align2::LEFT_CENTER, format!("Subscriber since {}", since.format("%B %Y")), FontId::proportional(13.0), crate::style::rgba(255, 255, 255, 190));
            }
            let br = Rect::from_min_size(pos2(rect.right() - 24.0 - 190.0, rect.center().y - 20.0), vec2(190.0, 40.0));
            if button_at(ui, br, egui::Id::new("nitro_manage"), "Manage Subscription", Color32::WHITE, Color32::from_gray(225), Color32::from_rgb(0x53, 0x3a, 0xb5)).on_hover_text("Opens on discord.com").clicked() {
                action = Some(StoreAction::Open("https://discord.com/settings/subscriptions".into()));
            }
        }
        None => {
            ui.painter().text(pos2(x, rect.top() + 40.0), Align2::LEFT_CENTER, "Unleash more fun with Nitro", strong(22.0), Color32::WHITE);
            ui.painter().text(pos2(x, rect.top() + 72.0), Align2::LEFT_CENTER, "Bigger uploads, custom emoji everywhere, HD streaming and more.", FontId::proportional(14.0), crate::style::rgba(255, 255, 255, 230));
            let br = Rect::from_min_size(pos2(rect.right() - 24.0 - 140.0, rect.center().y - 20.0), vec2(140.0, 40.0));
            if button_at(ui, br, egui::Id::new("nitro_get"), "Get Nitro", Color32::WHITE, Color32::from_gray(225), Color32::from_rgb(0x53, 0x3a, 0xb5)).on_hover_text("Opens on discord.com").clicked() {
                action = Some(StoreAction::Open("https://discord.com/nitro".into()));
            }
        }
    }
    action
}

/// The "Introducing Discord Orbs" banner at the top of Quests.
fn orbs_banner(ui: &mut Ui) -> Option<StoreAction> {
    let mut action = None;
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 190.0), Sense::hover());
    hgradient_rrect(ui.painter(), rect, 12.0, Color32::from_rgb(0x0b, 0x0c, 0x1e), Color32::from_rgb(0x2a, 0x1f, 0x6e));
    // A few orbs floating on the right.
    for (dx, dy, r) in [(0.78, 0.45, 46.0), (0.92, 0.25, 22.0), (0.64, 0.25, 14.0)] {
        paint_orb(ui, pos2(rect.left() + rect.width() * dx, rect.top() + rect.height() * dy), r);
    }
    let x = rect.left() + 28.0;
    ui.painter().text(pos2(x, rect.top() + 48.0), Align2::LEFT_CENTER, "INTRODUCING", strong(30.0), Color32::WHITE);
    ui.painter().text(pos2(x, rect.top() + 84.0), Align2::LEFT_CENTER, "DISCORD ORBS", strong(30.0), Color32::WHITE);
    ui.painter().text(pos2(x, rect.top() + 116.0), Align2::LEFT_CENTER, "Reward Your Play. Earn through Quests. Spend in the Shop.", FontId::proportional(14.0), crate::style::rgba(255, 255, 255, 220));
    let br = Rect::from_min_size(pos2(x, rect.top() + 136.0), vec2(150.0, 36.0));
    if button_at(ui, br, egui::Id::new("orbs_shop"), "Explore Orbs Shop", Color32::WHITE, Color32::from_gray(225), Color32::from_rgb(0x1e, 0x1f, 0x22)).clicked() {
        action = Some(StoreAction::Page(StorePage::Shop));
    }
    action
}

/// One quest tile: hero art, what to do, the reward and the buttons.
fn quest_tile(ui: &mut Ui, t: &Theme, q: &Quest, w: f32, nitro: bool) -> Option<StoreAction> {
    let mut action = None;
    let h = 315.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let p = ui.painter();
    p.rect(rect, 12.0, t.bg_secondary, Stroke::new(1.0_f32, overlay(0.12)));
    // Hero.
    let hero = Rect::from_min_size(rect.min, vec2(w, 140.0));
    let top_round = egui::Rounding { nw: 12.0, ne: 12.0, sw: 0.0, se: 0.0 };
    if let Some(url) = q.hero_url() {
        super::paint_cover(ui, hero, &url, top_round);
    } else {
        ui.painter().rect_filled(hero, top_round, t.bg_tertiary);
    }
    // Darken the bottom for the logo and text.
    let mut mesh = egui::Mesh::default();
    let fade = Rect::from_min_max(pos2(hero.left(), hero.top() + 50.0), hero.max);
    for (pt, c) in [(fade.left_top(), Color32::TRANSPARENT), (fade.right_top(), Color32::TRANSPARENT), (fade.right_bottom(), Color32::from_black_alpha(200)), (fade.left_bottom(), Color32::from_black_alpha(200))] {
        mesh.colored_vertex(pt, c);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
    if let Some(logo) = q.logo_url() {
        let lr = Rect::from_min_size(pos2(hero.left() + 14.0, hero.bottom() - 70.0), vec2(w * 0.4, 44.0));
        egui::Image::new(logo).maintain_aspect_ratio(true).fit_to_exact_size(lr.size()).paint_at(ui, lr);
    }
    let small = FontId::proportional(12.0);
    let publisher = &q.config.messages.game_publisher;
    if !publisher.is_empty() {
        let at = pos2(hero.left() + 12.0, hero.bottom() - 14.0);
        let lead = ui.painter().text(at, Align2::LEFT_CENTER, "Promoted by", FontId::proportional(14.0), crate::style::rgba(255, 255, 255, 220));
        let check = pos2(lead.right() + 11.0, at.y);
        ui.painter().circle_filled(check, 7.0, Color32::from_rgb(0x23, 0xa5, 0x5a));
        ui.painter().text(check, Align2::CENTER_CENTER, icon::CHECK, crate::style::icon_font(8.0), Color32::WHITE);
        ui.painter().text(pos2(check.x + 11.0, at.y), Align2::LEFT_CENTER, publisher, strong(14.0), Color32::WHITE);
    }
    if let Some(end) = parse_time(&q.config.expires_at) {
        let text = format!("Ends {date}", date = end.format("%-m/%-d"));
        ui.painter().text(pos2(hero.right() - 12.0, hero.bottom() - 14.0), Align2::RIGHT_CENTER, text, FontId::proportional(14.0), crate::style::rgba(255, 255, 255, 220));
    }

    // Body: the reward's picture, and beside it the quest, what it gives and how.
    let x = rect.left() + 16.0;
    let y = hero.bottom() + 18.0;
    // Reward thumbnail.
    let thumb = Rect::from_min_size(pos2(x, y), vec2(80.0, 80.0));
    ui.painter().rect_filled(thumb, 8.0, t.bg_tertiary);
    let reward = q.reward();
    match reward {
        Some(r) if r.kind == 4 => paint_orb(ui, thumb.center(), 26.0),
        Some(r) => {
            let art = r.asset.as_deref().filter(|a| !a.ends_with(".mp4") && *a != "PLACEHOLDER").map(discord::commerce::quest_asset);
            let video = r.asset.as_deref().filter(|a| a.ends_with(".mp4")).map(discord::commerce::quest_asset);
            let tile = q.config.assets.game_tile_dark.as_deref().filter(|a| *a != "PLACEHOLDER").map(discord::commerce::quest_asset);
            let frame = video.and_then(|v| crate::video::current_frame(ui.ctx(), &v, resp.hovered()));
            if let Some(src) = frame.or(art).or(tile) {
                egui::Image::new(src).rounding(8.0).paint_at(ui, thumb);
            }
        }
        None => {}
    }
    let tx = thumb.right() + 12.0;
    let text_w = rect.right() - 16.0 - tx;
    let name = format!("{name} QUEST", name = q.config.messages.quest_name.trim().to_uppercase());
    ui.painter().with_clip_rect(Rect::from_min_size(pos2(tx, y), vec2(text_w, 18.0))).text(pos2(tx, y + 8.0), Align2::LEFT_CENTER, name, strong(12.0), BRAND_TEXT);
    let y = y + 18.0;
    // Orbs: Nitro members get the boosted amount (Discord's "x1.2").
    let boosted = reward.filter(|r| r.kind == 4 && nitro).and_then(|r| r.premium_orb_quantity.filter(|p| Some(*p) != r.orb_quantity));
    let reward_name = match reward {
        Some(r) if r.kind == 4 => boosted.or(r.orb_quantity).map_or_else(|| r.messages.name.clone(), |n| format!("{n} Orbs")),
        Some(r) => r.messages.name.clone(),
        None => String::new(),
    };
    let title = ui.painter().layout(format!("Claim {reward_name}"), strong(16.0), t.header_primary, text_w);
    let title_h = title.size().y.min(42.0);
    let title_w = title.size().x;
    ui.painter().with_clip_rect(Rect::from_min_size(pos2(tx, y), vec2(text_w, 42.0))).galley(pos2(tx, y), title, t.header_primary);
    if let (Some(b), Some(base)) = (boosted, reward.and_then(|r| r.orb_quantity).filter(|b| *b > 0)) {
        let chip = format!("x{:.1}", b as f64 / base as f64);
        let g = ui.painter().layout_no_wrap(chip, strong(11.0), NITRO_PINK);
        let cr = Rect::from_min_size(pos2(tx + title_w + 6.0, y + 2.0), g.size() + vec2(10.0, 4.0));
        if cr.right() < rect.right() - 16.0 {
            ui.painter().rect_filled(cr, 4.0, NITRO_PINK.gamma_multiply(0.18));
            ui.painter().galley(cr.min + vec2(5.0, 2.0), g, NITRO_PINK);
        }
    }
    let reward_text = match (reward, boosted) {
        (Some(r), Some(n)) if r.kind == 4 => format!("{n} Orbs"),
        (Some(r), _) => r.messages.name_with_article.clone(),
        _ => String::new(),
    };
    let desc = ui.painter().layout(quest_text(q, &reward_text), FontId::proportional(13.0), t.text_muted, text_w);
    ui.painter().with_clip_rect(Rect::from_min_size(pos2(tx, y + title_h + 4.0), vec2(text_w, 36.0))).galley(pos2(tx, y + title_h + 4.0), desc, t.text_muted);

    // Progress (accepted quests).
    let by = rect.bottom() - 12.0 - 40.0;
    if q.enrolled() && !q.claimed() {
        let frac = if q.completed() { 1.0 } else { q.progress() };
        let track = Rect::from_min_max(pos2(x, by - 20.0), pos2(rect.right() - 16.0, by - 14.0));
        ui.painter().rect_filled(track, 3.0, overlay(0.2));
        ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(track.left() + track.width() * frac, track.bottom())), 3.0, BRAND);
        let label = if q.completed() { "Completed!".to_string() } else { format!("{}% complete", (frac * 100.0).round()) };
        ui.painter().text(pos2(x, by - 30.0), Align2::LEFT_CENTER, label, strong(12.0), t.header_primary);
    }
    if q.mobile_only() && !q.enrolled() {
        ui.painter().text(pos2(rect.right() - 16.0, by - 14.0), Align2::RIGHT_CENTER, "Complete on mobile", small, t.text_muted);
    }

    // Buttons.
    let half = (w - 24.0 - 8.0) / 2.0;
    let left = Rect::from_min_size(pos2(rect.left() + 12.0, by), vec2(half, 40.0));
    let right = Rect::from_min_size(pos2(rect.left() + 12.0 + half + 8.0, by), vec2(half, 40.0));
    let quest_page = format!("https://discord.com/quests/{}", q.id);
    let cta_label = q.config.cta_config.as_ref().and_then(|c| c.button_label.clone()).unwrap_or_else(|| if q.is_video() { "Learn More".into() } else { "Play Now".into() });
    let cta_link = q.config.cta_config.as_ref().and_then(|c| c.link.clone()).or_else(|| q.config.application.link.clone()).unwrap_or_else(|| quest_page.clone());
    if button_at(ui, left, egui::Id::new(("quest_cta", q.id.0)), &cta_label, overlay(0.16), overlay(0.24), t.header_primary).on_hover_text("Opens in your browser").clicked() {
        action = Some(StoreAction::Open(cta_link));
    }
    // Video quests play right here (accepting them first if needed).
    let watchable = q.video().is_some();
    let (label, fill, hover) = if q.claimed() {
        ("Claimed", overlay(0.12), overlay(0.12))
    } else if q.completed() {
        ("Claim Reward", BRAND, BRAND_HOVER)
    } else if watchable {
        ("Watch Video", BRAND, BRAND_HOVER)
    } else if q.enrolled() {
        ("Quest Accepted", overlay(0.12), overlay(0.16))
    } else {
        ("Accept Quest", BRAND, BRAND_HOVER)
    };
    let b = button_at(ui, right, egui::Id::new(("quest_main", q.id.0)), label, fill, hover, Color32::WHITE);
    let b = match label {
        "Claim Reward" => b.on_hover_text("Claiming opens on discord.com"),
        "Watch Video" if !q.enrolled() => b.on_hover_text("Accepts the quest and plays the video here"),
        "Quest Accepted" => b.on_hover_text("Progress counts while you play with Discord's desktop app running"),
        _ => b,
    };
    if b.clicked() {
        action = match label {
            "Accept Quest" => Some(StoreAction::Enroll(q.id, q.traffic_metadata_sealed.clone())),
            "Watch Video" => Some(StoreAction::Watch(q.id)),
            "Claim Reward" => Some(StoreAction::Open(quest_page)),
            _ => None,
        };
    }
    action
}

/// "Play Call of Duty for 15 minutes and win A 15m 2XP Token."
fn quest_text(q: &Quest, reward: &str) -> String {
    let game = &q.config.messages.game_title;
    let minutes = |t: &discord::commerce::QuestTask| t.target.div_ceil(60).max(1);
    match q.task() {
        Some(t) if t.kind.starts_with("WATCH_VIDEO") => format!("Watch the video to win {reward}!"),
        Some(t) if t.kind.starts_with("PLAY") => format!("Play {game} for {} minutes and win {reward}.", minutes(t)),
        Some(t) if t.kind.starts_with("STREAM") => format!("Stream {game} to a friend for {} minutes and win {reward}.", minutes(t)),
        _ => format!("Complete the quest in {game} and win {reward}."),
    }
}

/// One Shop product: a preview on your own avatar / name, then price.
/// Where the Shop is: its tab (0 Featured, 1 Browse, 2 Orbs Shop, 3 a
/// collection), the search, and Browse's filters (Item Type, as Discord
/// orders them, and Orbs Eligible).
#[derive(Clone, Default)]
struct ShopView {
    tab: u8,
    collection: usize,
    search: String,
    kinds: [bool; 5],
    orbs_only: bool,
}

/// A product's price in Orbs, if Orbs buy it.
fn orb_price(p: &ShopProduct) -> Option<&discord::commerce::Money> {
    p.prices.values().flat_map(|pr| pr.country_prices.prices.iter()).find(|m| m.currency == "discord_orb")
}

/// Cards per row and their width: Discord's four at most, 24 px apart.
fn shop_cols(w: f32) -> (usize, f32) {
    let cols = (((w + 24.0) / (220.0 + 24.0)).floor() as usize).clamp(1, 4);
    (cols, ((w - 24.0 * (cols as f32 - 1.0)) / cols as f32).floor())
}

fn shop_heading(ui: &mut Ui, t: &Theme, text: &str) {
    ui.label(RichText::new(text).font(strong(20.0)).color(t.header_primary));
    ui.add_space(16.0);
}

/// The products as Discord's cards, a row at a time.
fn product_grid(ui: &mut Ui, t: &Theme, list: &[&ShopProduct], w: f32, me: &discord::model::User, nitro: bool) -> Option<StoreAction> {
    let (cols, card_w) = shop_cols(w);
    let mut out = None;
    for row in list.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            for p in row {
                if let Some(a) = product_card(ui, t, p, card_w, me, nitro) {
                    out = Some(a);
                }
            }
        });
        ui.add_space(24.0);
    }
    out
}

/// A collection's banner with its logo; true when clicked.
fn collection_banner(ui: &mut Ui, t: &Theme, cat: &discord::commerce::ShopCategory, w: f32) -> bool {
    let banner_h = (w * 0.27).clamp(150.0, 300.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, banner_h), Sense::click());
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, 16.0, t.bg_secondary);
        if let Some(url) = cat.hero_banner_url.as_deref().or(cat.catalog_banner_url.as_deref()) {
            super::paint_cover(ui, rect, url, egui::Rounding::same(16.0));
        }
        if let Some(logo) = &cat.hero_logo_url {
            let lr = Rect::from_center_size(pos2(rect.left() + rect.width() * 0.25, rect.center().y), vec2(rect.width() * 0.36, banner_h * 0.6));
            egui::Image::new(logo.as_str()).maintain_aspect_ratio(true).fit_to_exact_size(lr.size()).paint_at(ui, lr);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// "◎ 320": your Orbs, as Discord's pill.
fn orbs_pill(ui: &mut Ui, t: &Theme, n: u64) {
    let g = ui.painter().layout_no_wrap(n.to_string(), strong(14.0), t.header_primary);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 42.0, 30.0), Sense::hover());
    ui.painter().rect(r, 8.0, overlay(0.08), Stroke::new(1.0_f32, overlay(0.2)));
    paint_orb(ui, pos2(r.left() + 17.0, r.center().y), 8.0);
    ui.painter().galley(pos2(r.left() + 31.0, r.center().y - g.size().y / 2.0), g, t.header_primary);
    resp.on_hover_text("Your Orbs");
}

/// One product as Discord's square card: the item on your avatar or name,
/// its name and price at the foot ("Buy for …" on hover), "ORBS EXCLUSIVE"
/// when only Orbs buy it. A click opens it on discord.com.
fn product_card(ui: &mut Ui, t: &Theme, p: &ShopProduct, w: f32, me: &discord::model::User, nitro: bool) -> Option<StoreAction> {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, w), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let hovered = resp.hovered();
    ui.painter().rect(rect, 8.0, Color32::from_rgb(0x1a, 0x1a, 0x1e), Stroke::new(1.0_f32, if hovered { overlay(0.24) } else { overlay(0.1) }));
    let art = Rect::from_min_max(rect.min + vec2(12.0, 12.0), pos2(rect.right() - 12.0, rect.bottom() - 72.0));
    match p.preview() {
        Some((0, url)) => {
            // Decoration on your avatar.
            let s = art.width().min(art.height()) * 0.78;
            let av = Rect::from_center_size(art.center(), vec2(s, s));
            paint_avatar(ui, av, Some(me.avatar_or_default(128)), me.display_name());
            egui::Image::new(url).paint_at(ui, av.expand(s * 0.1));
        }
        Some((2, url)) => {
            // Nameplate behind your name, like the member list.
            let row = Rect::from_center_size(art.center(), vec2(art.width(), 44.0));
            egui::Image::new(url).rounding(6.0).paint_at(ui, row);
            let av = Rect::from_center_size(pos2(row.left() + 24.0, row.center().y), vec2(28.0, 28.0));
            paint_avatar(ui, av, Some(me.avatar_or_default(64)), me.display_name());
            ui.painter().text(pos2(av.right() + 8.0, row.center().y), Align2::LEFT_CENTER, me.display_name(), strong(14.0), Color32::WHITE);
        }
        Some((_, url)) => {
            egui::Image::new(url).rounding(8.0).maintain_aspect_ratio(true).fit_to_exact_size(art.size()).paint_at(ui, art);
        }
        None => {
            ui.painter().text(art.center(), Align2::CENTER_CENTER, icon::SHOP, icon_font(28.0), t.interactive_muted);
        }
    }
    let orbs = orb_price(p);
    let money = if nitro { p.nitro_price().or(p.regular_price()) } else { p.regular_price() }.filter(|m| m.currency != "discord_orb");
    if orbs.is_some() && money.is_none() {
        let g = ui.painter().layout_no_wrap("ORBS EXCLUSIVE".to_string(), strong(11.0), Color32::BLACK);
        let pill = Rect::from_min_size(rect.min + vec2(12.0, 12.0), g.size() + vec2(28.0, 6.0));
        ui.painter().rect_filled(pill, 10.0, Color32::WHITE);
        paint_orb(ui, pos2(pill.left() + 10.0, pill.center().y), 5.0);
        ui.painter().galley(pill.min + vec2(21.0, 3.0), g, Color32::BLACK);
    }
    let x = rect.left() + 12.0;
    let clip = ui.painter().with_clip_rect(rect.shrink(4.0));
    // Price: Orbs with the orb, else money (the Nitro price with the Nitro mark).
    let price_text = match (money, orbs) {
        (Some(m), _) => m.display(),
        (None, Some(o)) => o.amount.to_string(),
        _ => String::new(),
    };
    if hovered && money.is_some() {
        clip.text(pos2(x, rect.bottom() - 64.0), Align2::LEFT_CENTER, &p.name, strong(16.0), Color32::WHITE);
        let b = Rect::from_min_max(pos2(x, rect.bottom() - 48.0), pos2(rect.right() - 12.0, rect.bottom() - 12.0));
        ui.painter().rect_filled(b, 8.0, BRAND);
        ui.painter().text(b.center(), Align2::CENTER_CENTER, format!("Buy for {price}", price = price_text), crate::style::medium(15.0), Color32::WHITE);
    } else {
        clip.text(pos2(x, rect.bottom() - 50.0), Align2::LEFT_CENTER, &p.name, strong(16.0), Color32::WHITE);
        let y = rect.bottom() - 25.0;
        let tx = match (money, orbs) {
            (None, Some(_)) => {
                paint_orb(ui, pos2(x + 8.0, y), 7.0);
                x + 20.0
            }
            (Some(_), _) if nitro && p.nitro_price().is_some() => {
                clip.text(pos2(x, y), Align2::LEFT_CENTER, icon::NITRO, icon_font(15.0), Color32::WHITE);
                x + 20.0
            }
            _ => x,
        };
        clip.text(pos2(tx, y), Align2::LEFT_CENTER, &price_text, strong(15.0), Color32::WHITE);
    }
    let tip = p.summary.trim();
    let resp = if tip.is_empty() { resp } else { resp.on_hover_text(tip) };
    resp.clicked().then(|| StoreAction::Open(format!("https://discord.com/shop#itemSkuId={}", p.sku_id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shop_lays_out_four_and_finds_orb_prices() {
        assert_eq!(shop_cols(1080.0), (4, 252.0));
        assert_eq!(shop_cols(500.0).0, 2);
        let p: ShopProduct = serde_json::from_value(serde_json::json!({ "prices": { "0": { "country_prices": { "prices": [{ "amount": 4100, "currency": "discord_orb", "exponent": 0 }] } } } })).unwrap();
        assert_eq!(orb_price(&p).map(|m| m.amount), Some(4100));
        assert!(orb_price(&ShopProduct::default()).is_none());
    }

    #[test]
    fn nitro_reward_reads_the_tenure_badge() {
        let since = (chrono::Local::now() - chrono::Duration::days(46 * 30)).to_rfc3339();
        let p = discord::model::UserProfile {
            badges: vec![discord::model::ProfileBadge { id: "premium_tenure_36_month_v2".into(), icon: "abc".into(), ..Default::default() }],
            premium_since: Some(since),
            ..Default::default()
        };
        let tn = tenure_of(&p).expect("a tenure badge");
        assert_eq!((tn.tier, tn.length.as_str()), ("Nitro Emerald", "3 Years"));
        assert!(tn.progress > 0.5 && tn.progress < 1.0, "46 months is most of the way through year 4: {}", tn.progress);
        assert_eq!(tn.badge, "https://cdn.discordapp.com/badge-icons/abc.png");
        assert!(tenure_of(&discord::model::UserProfile::default()).is_none());
    }
}
