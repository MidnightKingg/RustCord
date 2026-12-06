//! Discord's Discover → Servers, in the app (measured side by side with
//! Discord, 2026-12-05): the left column's Discover nav, a bar of categories
//! and Search, the banner on Home, and the servers as cards four to a row.
//! A card opens the server in Discord's preview mode (one you're in opens
//! as usual), with its bar to go Back or Join.

use super::guild_pages::strong;
use crate::app::RustCord;
use crate::style::{medium, Theme};
use discord::model::Id;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Key, Margin, Rect, ScrollArea, Sense, Stroke, TextEdit, Ui};
use serde_json::{json, Value};

/// The bar's tabs: Home (Discord's featured servers), then its main
/// categories by id. (Discord's Student Hubs isn't here.)
const TABS: [(&str, Option<u32>); 6] = [("Home", None), ("Gaming", Some(1)), ("Music", Some(2)), ("Entertainment", Some(3)), ("Science & Tech", Some(5)), ("Education", Some(6))];
const BAR_H: f32 = 49.0;
const HERO_H: f32 = 299.0;
/// The cards' column, centred: 4 × 302 px and the gaps.
const GRID_MAX: f32 = 1260.0;
const GAP: f32 = 16.0;
const CARD_MIN: f32 = 248.0;
const ONLINE: Color32 = Color32::from_rgb(0x23, 0xa5, 0x5a);
const BRAND: Color32 = Color32::from_rgb(0x58, 0x65, 0xf2);
const JOIN_TAG: &str = "discover:join";
const LURK_TAG: &str = "discover:preview";

/// Discord's white-outlined button on its blue bars, from `left` (centre line).
fn outline_button(ui: &mut Ui, left: egui::Pos2, label: &str, id: &str) -> egui::Response {
    let g = ui.painter().layout_no_wrap(label.to_string(), medium(14.0), Color32::WHITE);
    let r = Rect::from_min_size(pos2(left.x, left.y - 12.0), vec2(g.size().x + 20.0, 24.0));
    let resp = ui.interact(r, egui::Id::new(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(r, 4.0, Color32::from_white_alpha(26));
    }
    ui.painter().rect_stroke(r, 4.0, Stroke::new(1.0_f32, Color32::WHITE));
    ui.painter().galley(pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
    resp
}

/// Discover's app sections: title, apps, whether they're promoted.
type Sections = Vec<(String, Vec<Value>, bool)>;

/// Discover while it's open.
#[derive(Default)]
pub struct Discover {
    tab: usize,
    search: String,
    /// The search shown, once Enter is pressed in Search.
    query: Option<String>,
    /// On Apps rather than Servers, and its tab and search there.
    apps: bool,
    app_tab: usize,
    app_search: String,
    app_query: Option<String>,
}

/// A server as Discover lists it.
#[derive(Clone)]
struct Server {
    id: Id,
    name: String,
    description: String,
    icon: Option<String>,
    banner: Option<String>,
    online: u64,
    members: u64,
    verified: bool,
    partnered: bool,
}

/// Discord's list (`{ "guilds": [...] }`, or a bare array) as cards.
fn parse(v: &Value) -> Vec<Server> {
    let Some(list) = v["guilds"].as_array().or_else(|| v.as_array()) else { return Vec::new() };
    list.iter()
        .filter_map(|g| {
            let id = Id::from_value(&g["id"])?;
            let hash = |k: &str| g[k].as_str().map(String::from);
            // Discord's card picture: the discovery splash, else the invite splash, else the banner.
            let banner = hash("discovery_splash")
                .map(|h| format!("https://cdn.discordapp.com/discovery-splashes/{id}/{h}.jpg?size=600"))
                .or_else(|| hash("splash").map(|h| format!("https://cdn.discordapp.com/splashes/{id}/{h}.jpg?size=600")))
                .or_else(|| hash("banner").map(|h| format!("https://cdn.discordapp.com/banners/{id}/{h}.jpg?size=600")));
            let has = |f: &str| g["features"].as_array().is_some_and(|l| l.iter().any(|x| x.as_str() == Some(f)));
            Some(Server {
                id,
                name: g["name"].as_str()?.to_string(),
                description: g["description"].as_str().unwrap_or_default().to_string(),
                icon: hash("icon").map(|h| format!("https://cdn.discordapp.com/icons/{id}/{h}.png?size=128")),
                banner,
                online: g["approximate_presence_count"].as_u64().unwrap_or(0),
                members: g["approximate_member_count"].as_u64().unwrap_or(0),
                verified: has("VERIFIED"),
                partnered: has("PARTNERED"),
            })
        })
        .collect()
}

/// Columns and card width for a page `w` wide: as many 248+ px cards as fit, at most four.
fn grid(w: f32) -> (usize, f32) {
    let w = w.min(GRID_MAX);
    let cols = (((w + GAP) / (CARD_MIN + GAP)).floor() as usize).clamp(1, 4);
    (cols, (w - GAP * (cols as f32 - 1.0)) / cols as f32)
}

impl RustCord {
    /// Discord's Discover, on Servers (the rail's compass, Explore Discoverable Servers).
    pub fn open_discover(&mut self) {
        self.select_guild(None);
        self.add_server = None;
        self.discover = Some(Discover::default());
    }

    /// The left column on Discover: Discord's Apps (RustCord's App Directory) and Servers (here).
    pub fn discover_nav(&mut self, ui: &mut Ui, t: &Theme) {
        ui.spacing_mut().item_spacing.y = 2.0;
        let on_apps = self.discover.as_ref().is_some_and(|d| d.apps);
        let mut pick = None;
        for (label, on) in [("Apps", on_apps), ("Servers", !on_apps)] {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
            let r = r.shrink2(vec2(8.0, 0.0));
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if on || resp.hovered() {
                ui.painter().rect_filled(r, 8.0, if on { crate::style::overlay(0.12) } else { crate::style::overlay(0.06) });
            }
            let color = if on || resp.hovered() { t.header_primary } else { t.channel_default };
            let icon = Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), vec2(20.0, 20.0));
            if label == "Servers" {
                egui::Image::new(super::add_server::tinted_svg(if on { "discover-nav-servers-on" } else { "discover-nav-servers" }, super::add_server::RAIL_DISCOVER, color)).paint_at(ui, icon);
            } else {
                super::paint_icon(ui.painter(), icon, crate::style::icon::APPS, color);
            }
            ui.painter().text(pos2(r.left() + 44.0, r.center().y), Align2::LEFT_CENTER, label, medium(16.0), color);
            if resp.clicked() {
                pick = Some(label == "Apps");
            }
        }
        if let (Some(apps), Some(d)) = (pick, self.discover.as_mut()) {
            d.apps = apps;
        }
    }

    /// Discover's page: the bar, then Home's banner or a category's or a
    /// search's heading, and the cards.
    pub fn discover_ui(&mut self, ui: &mut Ui) {
        if self.discover.as_ref().is_some_and(|d| d.apps) {
            self.discover_apps_ui(ui);
            return;
        }
        // (A preview that worked opens once the gateway brings the server.)
        if let Some(Err(e)) = self.api_take(LURK_TAG) {
            self.lurking = None;
            self.open_when_joined = None;
            self.toast(format!("Couldn't open the server: {error}", error = e), true);
        }
        let t = self.theme.clone();
        let Some(d) = self.discover.as_ref() else { return };
        let (tab, query) = (d.tab, d.query.clone());
        let (tag, path) = match (&query, TABS[tab].1) {
            (Some(q), _) => (format!("discover:search:{q}"), format!("/discoverable-guilds/search?query={}&limit=48", url::form_urlencoded::byte_serialize(q.as_bytes()).collect::<String>())),
            (None, Some(c)) => (format!("discover:cat:{c}"), format!("/discoverable-guilds?offset=0&limit=48&categories={c}")),
            (None, None) => ("discover:home".to_string(), "/discoverable-guilds?offset=0&limit=48".to_string()),
        };
        self.api_get_once(&tag, path);
        let servers = self.api_result(&tag).map(|r| r.as_ref().map(parse).map_err(Clone::clone));
        let home = query.is_none() && tab == 0;
        let page = ui.max_rect();

        let Some(d) = self.discover.as_mut() else { return };
        let labels: Vec<String> = TABS.iter().map(|(l, _)| l.to_string()).collect();
        let (pick_tab, enter) = bar(ui, &t, page, &labels, query.is_none().then_some(tab), home, &mut d.search, false);
        if enter {
            let q = d.search.trim().to_string();
            d.query = (!q.is_empty()).then_some(q);
        }
        if let Some(i) = pick_tab {
            d.tab = i;
            d.query = None;
            d.search.clear();
        }
        let bar = Rect::from_min_size(page.min, vec2(page.width(), BAR_H));

        // The page under the bar.
        let body = Rect::from_min_max(pos2(page.left(), bar.bottom()), page.max);
        let mut open = None;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body), |ui| {
            ScrollArea::vertical().id_salt(("discover_page", tab, query.clone())).auto_shrink([false, false]).show(ui, |ui| {
                let (cols, card_w) = grid(ui.available_width() - 64.0);
                let grid_w = card_w * cols as f32 + GAP * (cols as f32 - 1.0);
                let left = ui.max_rect().left() + (ui.available_width() - grid_w) / 2.0;
                if home {
                    let (hero, _) = ui.allocate_exact_size(vec2(ui.available_width(), HERO_H), Sense::hover());
                    hero_fill(ui.painter(), hero, true);
                    hero_text(ui, hero, left + 11.0, "FIND YOUR COMMUNITY\nON DISCORD", "From gaming, to music, to learning, there's a place for you.");
                }
                ui.add_space(24.0);
                let heading = match (&query, tab) {
                    (Some(q), _) => format!("Results for “{query}”", query = q),
                    (None, 0) => "Featured Servers".to_string(),
                    (None, i) => TABS[i].0.to_string(),
                };
                let (hr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
                ui.painter().text(pos2(left + 11.0, hr.center().y), Align2::LEFT_CENTER, heading, strong(20.0), t.header_primary);
                ui.add_space(16.0);
                match &servers {
                    None => {
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| ui.add(egui::Spinner::new().size(28.0)));
                    }
                    Some(Err(e)) => {
                        ui.add_space(24.0);
                        ui.vertical_centered(|ui| {
                            ui.label(egui::RichText::new(format!("Couldn't load servers: {error}", error = e)).size(15.0).color(t.text_muted));
                        });
                    }
                    Some(Ok(list)) if list.is_empty() => {
                        ui.add_space(24.0);
                        ui.vertical_centered(|ui| ui.label(egui::RichText::new("No servers found.").size(15.0).color(t.text_muted)));
                    }
                    Some(Ok(list)) => {
                        let card_h = (card_w * 146.0 / 302.0).round() + 174.0;
                        for row in list.chunks(cols) {
                            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), card_h), Sense::hover());
                            for (i, s) in row.iter().enumerate() {
                                let rect = Rect::from_min_size(pos2(left + i as f32 * (card_w + GAP), line.top()), vec2(card_w, card_h));
                                if ui.is_rect_visible(rect) && server_card(ui, &t, rect, s).clicked() {
                                    open = Some(s.clone());
                                }
                            }
                            ui.add_space(GAP);
                        }
                    }
                }
                ui.add_space(32.0);
            });
        });
        if let Some(s) = open {
            if self.store.guilds.contains_key(&s.id) {
                self.select_guild(Some(s.id));
            } else if !self.api_pending.contains(LURK_TAG) {
                // Discord's preview: in the server as a lurker, until Back or Join.
                let session = self.store.session_id.clone().unwrap_or_default();
                log::info!("discover: previewing {}", s.id);
                self.lurking = Some(s.id);
                self.open_when_joined = Some(s.id);
                self.api(LURK_TAG, reqwest::Method::PUT, format!("/guilds/{}/members/@me?lurker=true&session_id={session}", s.id), Some(json!({})));
            }
        }
    }

    /// Discord's blue bar over a server you're previewing: Back (leave it,
    /// back to Discover), "You are currently in preview mode…", and Join.
    pub fn preview_bar(&mut self, ctx: &egui::Context) {
        match self.api_take(JOIN_TAG) {
            Some(Ok(_)) => self.lurking = None,
            Some(Err(e)) => self.toast(format!("Couldn't join the server: {error}", error = e), true),
            None => {}
        }
        let Some(g) = self.lurking.filter(|g| self.current_guild == Some(*g) && self.store.guilds.contains_key(g)) else { return };
        let name = self.store.guilds.get(&g).map(|gs| gs.guild.name.clone()).unwrap_or_default();
        let busy = self.api_pending.contains(JOIN_TAG);
        let (mut back, mut join) = (false, false);
        egui::TopBottomPanel::top("preview_bar").exact_height(40.0).show_separator_line(false).frame(egui::Frame::none().fill(BRAND)).show(ctx, |ui| {
            let r = ui.max_rect();
            back = outline_button(ui, pos2(r.left() + 8.0, r.center().y), &format!("←  {}", "Back"), "preview_back").clicked();
            let line = ui.painter().layout_no_wrap("You are currently in preview mode. Join this server to start chatting!".to_string(), medium(14.0), Color32::WHITE);
            let label = if busy { "Joining…".to_string() } else { format!("Join {name}") };
            let join_w = ui.painter().layout_no_wrap(label.clone(), medium(14.0), Color32::WHITE).size().x + 20.0;
            let x = r.center().x - (line.size().x + 12.0 + join_w) / 2.0;
            ui.painter().galley(pos2(x, r.center().y - line.size().y / 2.0), line.clone(), Color32::WHITE);
            join = outline_button(ui, pos2(x + line.size().x + 12.0, r.center().y), &label, "preview_join").clicked() && !busy;
        });
        if back {
            log::info!("discover: leaving the preview of {g}");
            self.api("discover:leave", reqwest::Method::DELETE, format!("/users/@me/guilds/{g}"), Some(json!({ "lurking": true })));
            self.lurking = None;
            self.open_discover();
        } else if join {
            log::info!("discover: joining {g}");
            self.api(JOIN_TAG, reqwest::Method::PUT, format!("/guilds/{g}/members/@me?lurker=false"), Some(json!({})));
        }
    }

}

impl RustCord {
    /// Discover → Apps (Discord's, 2026-12-05): Featured (the App Directory's
    /// collections) and its categories as tabs, the banner on Featured, and
    /// the apps as cards; a card opens the app's page in the App Directory.
    fn discover_apps_ui(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        self.want_app_collections();
        self.api_get_once("discover:app-categories", "/application-directory-static/categories?locale=en-GB");
        // (Without Discord's category list, only Featured shows.)
        let cats: Vec<(u64, String)> = match self.api_result("discover:app-categories") {
            Some(Ok(v)) => v.as_array().into_iter().flatten().filter_map(|c| Some((c["id"].as_u64()?, c["name"].as_str()?.to_string()))).collect(),
            _ => Vec::new(),
        };
        let Some(d) = self.discover.as_ref() else { return };
        let (tab, query) = (d.app_tab.min(cats.len()), d.app_query.clone());
        let featured = tab == 0 && query.is_none();
        let search_tag = (!featured).then(|| {
            let q = query.clone().unwrap_or_default();
            let cat = tab.checked_sub(1).and_then(|i| cats.get(i)).map(|(id, _)| format!("&category_id={id}")).unwrap_or_default();
            (format!("discover:apps:{tab}:{q}"), format!("/application-directory-static/search?query={}&page=1&page_size=48&locale=en-GB{cat}", url::form_urlencoded::byte_serialize(q.as_bytes()).collect::<String>()))
        });
        if let Some((tag, path)) = &search_tag {
            self.api_get_once(tag, path.clone());
        }
        // (Section title, its apps, whether they're promoted.)
        let sections: Option<Result<Sections, String>> = match &search_tag {
            None => self.api_result(super::app_directory::COLLECTIONS).map(|r| {
                r.as_ref().map_err(|e| e.clone()).map(|v: &Value| {
                    let mut list: Vec<&Value> = v.as_array().into_iter().flatten().collect();
                    list.sort_by_key(|c| c["position"].as_i64().unwrap_or(0));
                    list.into_iter()
                        .map(|c| {
                            let title = c["title"].as_str().unwrap_or_default().to_string();
                            let apps: Vec<Value> = c["application_directory_collection_items"].as_array().into_iter().flatten().map(|i| i["application"].clone()).filter(|a| a["id"].is_string()).collect();
                            let promoted = title.starts_with("Promoted");
                            (title, apps, promoted)
                        })
                        .filter(|(_, apps, _)| !apps.is_empty())
                        .collect()
                })
            }),
            Some((tag, _)) => self.api_result(tag).map(|r| {
                r.as_ref().map_err(|e| e.clone()).map(|v: &Value| {
                    let apps: Vec<Value> = v["results"].as_array().into_iter().flatten().filter(|r| r["type"] == 1).map(|r| r["data"].clone()).collect();
                    let title = match (&query, tab) {
                        (Some(q), _) => format!("Results for “{query}”", query = q),
                        (None, i) => cats.get(i - 1).map(|c| c.1.clone()).unwrap_or_default(),
                    };
                    vec![(title, apps, false)]
                })
            }),
        };
        let page = ui.max_rect();
        let Some(d) = self.discover.as_mut() else { return };
        let mut labels = vec!["Featured".to_string()];
        labels.extend(cats.iter().map(|c| c.1.clone()));
        let (pick_tab, enter) = bar(ui, &t, page, &labels, query.is_none().then_some(tab), featured, &mut d.app_search, true);
        if enter {
            let q = d.app_search.trim().to_string();
            d.app_query = (!q.is_empty()).then_some(q);
        }
        if let Some(i) = pick_tab {
            d.app_tab = i;
            d.app_query = None;
            d.app_search.clear();
        }
        let body = Rect::from_min_max(pos2(page.left(), page.top() + BAR_H), page.max);
        let mut open = None;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body), |ui| {
            ScrollArea::vertical().id_salt(("discover_apps", tab, query.clone())).auto_shrink([false, false]).show(ui, |ui| {
                let (cols, card_w) = grid(ui.available_width() - 64.0);
                let grid_w = card_w * cols as f32 + GAP * (cols as f32 - 1.0);
                let left = ui.max_rect().left() + (ui.available_width() - grid_w) / 2.0;
                if featured {
                    let (hero, _) = ui.allocate_exact_size(vec2(ui.available_width(), HERO_H), Sense::hover());
                    hero_fill(ui.painter(), hero, true);
                    hero_text(ui, hero, left, "FIND THINGS TO DO\nTOGETHER", "Bring the fun to your hangouts with apps for games, music, creative tools, and more.");
                }
                match &sections {
                    None => {
                        ui.add_space(64.0);
                        ui.vertical_centered(|ui| ui.add(egui::Spinner::new().size(28.0)));
                    }
                    Some(Err(e)) => {
                        ui.add_space(48.0);
                        ui.vertical_centered(|ui| ui.label(egui::RichText::new(format!("Couldn't load apps: {error}", error = e)).size(15.0).color(t.text_muted)));
                    }
                    Some(Ok(list)) => {
                        let card_h = (card_w * 165.0 / 296.0).round() + 136.0;
                        for (title, apps, promoted) in list {
                            ui.add_space(24.0);
                            let (hr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
                            ui.painter().text(pos2(left, hr.center().y), Align2::LEFT_CENTER, title, strong(20.0), t.header_primary);
                            ui.add_space(16.0);
                            if apps.is_empty() {
                                ui.vertical_centered(|ui| ui.label(egui::RichText::new("No apps found. Try a different search.").size(15.0).color(t.text_muted)));
                            }
                            for row in apps.chunks(cols) {
                                let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), card_h), Sense::hover());
                                for (i, a) in row.iter().enumerate() {
                                    let rect = Rect::from_min_size(pos2(left + i as f32 * (card_w + GAP), line.top()), vec2(card_w, card_h));
                                    if ui.is_rect_visible(rect) && app_card(ui, &t, rect, a, *promoted).clicked() {
                                        open = Some(a.clone());
                                    }
                                }
                                ui.add_space(GAP);
                            }
                        }
                    }
                }
                ui.add_space(32.0);
            });
        });
        if let Some(a) = open {
            self.open_app_page(a);
        }
    }
}

/// Discover's bar: its icon, `tabs` (`on` underlined), and Search at the
/// right; over the banner's top on a page with one. Returns the tab clicked
/// and whether Enter was pressed in Search.
#[allow(clippy::too_many_arguments)]
fn bar(ui: &mut Ui, t: &Theme, page: Rect, tabs: &[String], on: Option<usize>, banner: bool, search: &mut String, apps: bool) -> (Option<usize>, bool) {
    let bar = Rect::from_min_size(page.min, vec2(page.width(), BAR_H));
    if banner {
        hero_fill(ui.painter(), bar, false);
    }
    ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0_f32, t.border_subtle));
    let mut pick = None;
    let mut x = bar.left() + 16.0;
    let icon = Rect::from_center_size(pos2(x + 12.0, bar.center().y), vec2(22.0, 22.0));
    if apps {
        super::paint_icon(ui.painter(), icon, crate::style::icon::APPS, t.header_primary);
    } else {
        egui::Image::new(super::add_server::tinted_svg("discover-bar", super::add_server::RAIL_DISCOVER, t.header_primary)).paint_at(ui, icon);
    }
    x += 44.0;
    for (i, label) in tabs.iter().enumerate() {
        let selected = on == Some(i);
        let g = ui.painter().layout_no_wrap(label.clone(), medium(15.0), Color32::WHITE);
        let r = Rect::from_min_size(pos2(x, bar.top()), vec2(g.size().x, BAR_H - 1.0));
        let resp = ui.interact(r, egui::Id::new(("discover_tab", apps, i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let color = if selected || resp.hovered() { t.header_primary } else { t.header_secondary };
        ui.painter().galley_with_override_text_color(pos2(x, bar.center().y - g.size().y / 2.0), g.clone(), color);
        if selected {
            ui.painter().rect_filled(Rect::from_min_max(pos2(x, bar.bottom() - 3.0), pos2(x + g.size().x, bar.bottom() - 1.0)), 1.0, t.header_primary);
        }
        if resp.clicked() {
            pick = Some(i);
        }
        x += g.size().x + 24.0;
    }
    let field = Rect::from_min_size(pos2(bar.right() - 16.0 - 240.0, bar.center().y - 16.0), vec2(240.0, 32.0));
    ui.painter().rect(field, 8.0, Color32::from_black_alpha(60), Stroke::new(1.0_f32, crate::style::rgba(151, 151, 159, 51)));
    ui.painter().text(pos2(field.left() + 16.0, field.center().y), Align2::CENTER_CENTER, crate::style::icon::SEARCH, crate::style::icon_font(14.0), t.interactive_normal);
    let edit = TextEdit::singleline(search)
        .id(egui::Id::new(("discover_search", apps)))
        .frame(false)
        .margin(Margin::symmetric(0.0, 0.0))
        .hint_text(egui::RichText::new("Search").color(t.text_muted))
        .font(FontId::proportional(15.0))
        .text_color(t.text_normal)
        .vertical_align(egui::Align::Center);
    let resp = ui.put(Rect::from_min_max(pos2(field.left() + 32.0, field.top() + 1.0), pos2(field.right() - 8.0, field.bottom() - 1.0)), edit);
    (pick, resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
}

/// The banner's headline (Ginto Nord capitals, broken where Discord breaks
/// it) and the line under it, from `left`.
fn hero_text(ui: &Ui, hero: Rect, left: f32, head: &str, sub: &str) {
    let font = FontId::new(46.0, egui::FontFamily::Name(crate::style::GINTO_BOLD.into()));
    let head = ui.painter().layout(head.to_string(), font, Color32::WHITE, hero.right() - left - 32.0);
    let top = hero.top() + 88.0;
    let below = top + head.size().y;
    ui.painter().galley(pos2(left, top), head, Color32::WHITE);
    ui.painter().text(pos2(left, below + 12.0), Align2::LEFT_TOP, sub, FontId::proportional(16.0), crate::style::rgba(219, 222, 225, 255));
}

/// One app's card, as Discord's: its cover, icon, name, category (and
/// "Promoted"), and two lines of its description.
fn app_card(ui: &mut Ui, t: &Theme, rect: Rect, app: &Value, promoted: bool) -> egui::Response {
    let id = app["id"].as_str().unwrap_or_default();
    let resp = ui.interact(rect, egui::Id::new(("discover_app", id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let bg = if resp.hovered() { Color32::from_rgb(0x1f, 0x1f, 0x23) } else { Color32::from_rgb(0x17, 0x17, 0x19) };
    ui.painter().rect(rect, 8.0, bg, Stroke::new(1.0_f32, crate::style::overlay(0.08)));
    let banner = Rect::from_min_size(rect.min, vec2(rect.width(), (rect.width() * 165.0 / 296.0).round()));
    let round = egui::Rounding { nw: 8.0, ne: 8.0, sw: 0.0, se: 0.0 };
    match app["cover_image"].as_str() {
        Some(h) => super::paint_cover(ui, banner, &format!("https://cdn.discordapp.com/app-icons/{id}/{h}.png?size=600"), round),
        None => {
            ui.painter().rect_filled(banner, round, t.bg_tertiary);
        }
    }
    let icon = Rect::from_min_size(pos2(rect.left() + 12.0, banner.bottom() - 26.0), vec2(48.0, 48.0));
    ui.painter().rect_filled(icon.expand(3.0), 12.0, bg);
    match app["icon"].as_str() {
        Some(h) => egui::Image::new(format!("https://cdn.discordapp.com/app-icons/{id}/{h}.png?size=96")).rounding(10.0).paint_at(ui, icon),
        None => {
            ui.painter().rect_filled(icon, 10.0, t.accent);
        }
    }
    let x = rect.left() + 16.0;
    let clip = ui.painter().with_clip_rect(rect.shrink(1.0));
    clip.text(pos2(x, banner.bottom() + 42.0), Align2::LEFT_CENTER, app["name"].as_str().unwrap_or_default(), strong(16.0), t.header_primary);
    let mut sub = app["categories"][0]["name"].as_str().map(String::from).unwrap_or_default();
    if promoted {
        if !sub.is_empty() {
            sub.push_str(" • ");
        }
        sub.push_str("Promoted");
    }
    clip.text(pos2(x, banner.bottom() + 64.0), Align2::LEFT_CENTER, sub, FontId::proportional(12.0), t.header_secondary);
    let mut job = egui::text::LayoutJob::simple(app["description"].as_str().unwrap_or_default().replace('\n', " "), FontId::proportional(14.0), t.text_normal, rect.width() - 32.0);
    job.wrap.max_rows = 2;
    let g = ui.painter().layout_job(job);
    ui.painter().galley(pos2(x, banner.bottom() + 80.0), g, t.text_normal);
    resp
}

/// Discord's banner on Home: blue at the left fading to near black at the
/// right, and with `fade` a little darker at the bottom (the bar over its
/// top has the top's colours).
fn hero_fill(p: &egui::Painter, r: Rect, fade: bool) {
    let stops = [(0.0, Color32::from_rgb(0x20, 0x43, 0x82)), (0.45, Color32::from_rgb(0x15, 0x12, 0x55)), (1.0, Color32::from_rgb(0x08, 0x07, 0x21))];
    let mut mesh = egui::Mesh::default();
    for (i, (at, c)) in stops.iter().enumerate() {
        let x = r.left() + r.width() * at;
        mesh.colored_vertex(pos2(x, r.top()), *c);
        mesh.colored_vertex(pos2(x, r.bottom()), if fade { c.gamma_multiply(0.85).to_opaque() } else { *c });
        if i > 0 {
            let k = (i as u32) * 2;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

/// The server's icon in a squircle ringed in `ring`, or its initials.
fn server_icon(ui: &Ui, t: &Theme, r: Rect, s: &Server, ring: Color32) {
    super::fill_squircle(ui.painter(), r.expand(4.0), ring);
    let drawn = s.icon.as_deref().is_some_and(|url| super::paint_squircle_image(ui, r, url));
    if !drawn {
        super::fill_squircle(ui.painter(), r, t.bg_tertiary);
        let initials: String = s.name.split_whitespace().filter_map(|w| w.chars().next()).take(3).collect();
        ui.painter().text(r.center(), Align2::CENTER_CENTER, initials, medium(r.height() * 0.35), t.header_primary);
    }
}

/// Verified (green) or partnered (blue) badge, then the name.
fn name_row(ui: &mut Ui, s: &Server, size: f32, color: Color32) {
    let badge = if s.verified { Some(ONLINE) } else if s.partnered { Some(BRAND) } else { None };
    if let Some(fill) = badge {
        let (r, _) = ui.allocate_exact_size(vec2(size * 0.8 + 4.0, size), Sense::hover());
        let c = pos2(r.left() + size * 0.4, r.center().y);
        ui.painter().circle_filled(c, size * 0.4, fill);
        ui.painter().text(c, Align2::CENTER_CENTER, crate::style::icon::CHECK, crate::style::icon_font(size * 0.45), Color32::WHITE);
    }
    ui.add(egui::Label::new(egui::RichText::new(&s.name).font(strong(size)).color(color)).truncate());
}

/// 12345 → "12,345".
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "● 1,036,048 Online   ● 4,621,884 Members", from `at` (left, centre line).
fn paint_counts(ui: &Ui, t: &Theme, at: egui::Pos2, s: &Server) {
    let mut x = at.x;
    for (dot, text) in [(ONLINE, format!("{n} Online", n = grouped(s.online))), (crate::style::rgba(128, 132, 142, 255), format!("{n} Members", n = grouped(s.members)))] {
        ui.painter().circle_filled(pos2(x + 4.0, at.y), 4.0, dot);
        let r = ui.painter().text(pos2(x + 12.0, at.y), Align2::LEFT_CENTER, text, FontId::proportional(12.0), t.header_secondary);
        x = r.right() + 16.0;
    }
}

/// One server's card: its picture, icon, badge and name, description (three
/// lines at most) and counts.
fn server_card(ui: &mut Ui, t: &Theme, rect: Rect, s: &Server) -> egui::Response {
    let resp = ui.interact(rect, egui::Id::new(("discover_card", s.id.0)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let bg = if resp.hovered() { Color32::from_rgb(0x1f, 0x1f, 0x23) } else { Color32::from_rgb(0x17, 0x17, 0x19) };
    ui.painter().rect(rect, 8.0, bg, Stroke::new(1.0_f32, crate::style::overlay(0.08)));
    let banner = Rect::from_min_size(rect.min, vec2(rect.width(), (rect.width() * 146.0 / 302.0).round()));
    let round = egui::Rounding { nw: 8.0, ne: 8.0, sw: 0.0, se: 0.0 };
    match &s.banner {
        Some(url) => super::paint_cover(ui, banner, url, round),
        None => {
            ui.painter().rect_filled(banner, round, t.bg_tertiary);
        }
    }
    let icon = Rect::from_min_size(pos2(rect.left() + 16.0, banner.bottom() - 28.0), vec2(48.0, 48.0));
    server_icon(ui, t, icon, s, bg);
    let mut body = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(rect.left() + 16.0, banner.bottom() + 28.0), pos2(rect.right() - 16.0, rect.bottom() - 32.0))));
    body.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        name_row(ui, s, 16.0, t.header_primary);
    });
    body.add_space(4.0);
    let mut job = egui::text::LayoutJob::simple(s.description.clone(), FontId::proportional(14.0), t.text_normal, rect.width() - 32.0);
    job.wrap.max_rows = 3;
    body.label(job);
    paint_counts(ui, t, pos2(rect.left() + 16.0, rect.bottom() - 24.0), s);
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_is_four_wide_at_most_and_shrinks() {
        assert_eq!(grid(1481.0).0, 4);
        assert!((grid(1481.0).1 - 303.0).abs() < 0.5, "Discord's 302 px cards at 1920 px");
        assert_eq!(grid(600.0).0, 2);
        assert_eq!(grid(200.0).0, 1);
    }

    #[test]
    fn servers_read_from_discords_list() {
        let v = json!({ "guilds": [{ "id": "1", "name": "Midjourney", "description": "d", "icon": "abc", "discovery_splash": "s", "approximate_presence_count": 765352, "approximate_member_count": 18110899, "features": ["VERIFIED"] }] });
        let s = &parse(&v)[0];
        assert_eq!((s.name.as_str(), s.online, s.members, s.verified, s.partnered), ("Midjourney", 765352, 18110899, true, false));
        assert_eq!(s.banner.as_deref(), Some("https://cdn.discordapp.com/discovery-splashes/1/s.jpg?size=600"));
        assert!(parse(&json!({})).is_empty());
    }
}
