//! "Leaving RustCord": before a link to a site that isn't Discord's opens in
//! the browser, a dialog shows where it really goes (a link's text can say
//! anything), as Discord's own "Leaving Discord" does. Sites you trust skip
//! it from then on.

use crate::app::RustCord;
use eframe::egui::{self, vec2, Align2, Color32, FontFamily, FontId, Key, Order, RichText, Sense, Stroke};

/// Discord's own sites: their links open straight away.
const DISCORD_HOSTS: [&str; 10] = ["discord.com", "discord.gg", "discord.gift", "discord.new", "discord.media", "discord.co", "discordapp.com", "discordapp.net", "discordstatus.com", "dis.gd"];

/// The host of a web link, lowercase.
pub fn host(url: &str) -> Option<String> {
    url::Url::parse(url).ok()?.host_str().map(|h| h.trim_end_matches('.').to_ascii_lowercase())
}

/// Where a Discord web link goes inside the app, as Discord's own client
/// follows it rather than opening the website.
#[derive(Debug, PartialEq)]
pub enum InApp {
    /// discord.com/channels/@me: Home.
    Home,
    Guild(discord::model::Id),
    /// A channel (a DM's has no server), at a message when it names one.
    Channel { channel: discord::model::Id, message: Option<discord::model::Id> },
    Event { guild: discord::model::Id, event: discord::model::Id },
}

/// [`InApp`] for a discord.com (or ptb / canary, or discordapp.com) link
/// to a channel, a message, a server or an event; None for anything else.
pub fn in_app(url: &str) -> Option<InApp> {
    use discord::model::Id;
    let u = url::Url::parse(url).ok()?;
    let h = u.host_str()?.to_ascii_lowercase();
    if !["discord.com", "discordapp.com"].iter().any(|d| under(&h, d)) {
        return None;
    }
    let seg: Vec<&str> = u.path_segments()?.filter(|s| !s.is_empty()).collect();
    let id = |s: &str| s.parse::<u64>().ok().filter(|n| *n > 0).map(Id);
    match seg.as_slice() {
        ["channels", "@me"] => Some(InApp::Home),
        ["channels", g] => Some(InApp::Guild(id(g)?)),
        ["channels", g, c, rest @ ..] => {
            if *g != "@me" {
                id(g)?;
            }
            let message = match rest {
                [] => None,
                [m] => Some(id(m)?),
                _ => return None,
            };
            Some(InApp::Channel { channel: id(c)?, message })
        }
        ["events", g, e] => Some(InApp::Event { guild: id(g)?, event: id(e)? }),
        _ => None,
    }
}

/// `host` is `domain` or one of its subdomains.
fn under(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

/// The open link waiting for the person's answer, and the "trust" tick.
pub struct Leaving {
    url: String,
    host: String,
    trust: bool,
}

impl RustCord {
    /// A Discord link to somewhere you can go in RustCord: go there (a
    /// message link jumps to the message, an event link opens the server's
    /// events), as Discord's app does. False for anything else, or a place
    /// you're not in, which then opens on the web as before.
    pub fn open_in_app(&mut self, url: &str) -> bool {
        match in_app(url) {
            Some(InApp::Home) => self.select_guild(None),
            Some(InApp::Guild(g)) if self.store.guilds.contains_key(&g) => self.select_guild(Some(g)),
            Some(InApp::Channel { channel, message }) if self.store.channels.contains_key(&channel) => match message {
                Some(m) => self.jump_to(channel, m),
                None => {
                    let guild = self.store.channels.get(&channel).and_then(|c| c.guild_id);
                    self.select_guild(guild);
                    self.select_channel(Some(channel));
                }
            },
            Some(InApp::Event { guild, .. }) if self.store.guilds.contains_key(&guild) => {
                self.select_guild(Some(guild));
                self.open_events(guild, false);
            }
            _ => return false,
        }
        true
    }

    /// May `url` open without asking? Discord's sites and trusted ones may.
    pub fn link_trusted(&self, url: &str) -> bool {
        let Some(h) = host(url) else { return false };
        if self.rencord.enabled("AlwaysTrust").is_some() {
            return true;
        }
        DISCORD_HOSTS.iter().any(|d| under(&h, d)) || self.prefs.trusted_domains.iter().any(|d| under(&h, d))
    }

    /// A link that would leave RustCord: hold it and ask first.
    pub fn ask_before_leaving(&mut self, url: String) {
        let host = host(&url).unwrap_or_default();
        self.leaving = Some(Leaving { url, host, trust: false });
    }

    pub fn leaving_ui(&mut self, ctx: &egui::Context) {
        let Some(l) = self.leaving.as_mut() else { return };
        let t = self.theme.clone();
        let screen = ctx.screen_rect();
        let (mut go, mut back) = (false, ctx.input(|i| i.key_pressed(Key::Escape)));
        egui::Area::new(egui::Id::new("leaving_dim")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let (_, r) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(170));
            back |= r.clicked();
        });
        let bold = |s: f32| FontId::new(s, FontFamily::Name(crate::style::BOLD.into()));
        egui::Area::new(egui::Id::new("leaving")).order(Order::Tooltip).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
            egui::Frame::none().fill(t.surface_high).rounding(12.0).stroke(Stroke::new(1.0_f32, super::modal_border(&t))).inner_margin(24.0).show(ui, |ui| {
                ui.set_width(392.0);
                ui.label(RichText::new("Leaving RustCord").font(bold(20.0)).color(t.header_primary));
                ui.add_space(8.0);
                ui.label(RichText::new("This link is taking you to the following website").size(14.0).color(t.text_normal));
                ui.add_space(8.0);
                egui::Frame::none().fill(Color32::from_black_alpha(46)).rounding(6.0).inner_margin(10.0).show(ui, |ui| {
                    ui.set_width(372.0);
                    ui.add(egui::Label::new(RichText::new(&l.url).font(crate::style::medium(14.0)).color(t.header_primary)).wrap());
                });
                ui.add_space(12.0);
                if !l.host.is_empty() {
                    // A box with its label, the whole row clickable.
                    let label = ui.painter().layout_no_wrap(format!("Trust {} links from now on", l.host), FontId::proportional(14.0), t.text_normal);
                    let (row, resp) = ui.allocate_exact_size(vec2(24.0 + 8.0 + label.size().x, 24.0), Sense::click());
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    let b = egui::Rect::from_min_size(row.min + vec2(2.0, 2.0), vec2(20.0, 20.0));
                    if l.trust {
                        ui.painter().rect_filled(b, 4.0, Color32::from_rgb(0x58, 0x65, 0xf2));
                        let p = |x: f32, y: f32| b.min + vec2(x, y);
                        ui.painter().line_segment([p(5.0, 10.5), p(8.5, 14.0)], Stroke::new(2.0_f32, Color32::WHITE));
                        ui.painter().line_segment([p(8.5, 14.0), p(15.0, 6.5)], Stroke::new(2.0_f32, Color32::WHITE));
                    } else {
                        ui.painter().rect_stroke(b, 4.0, Stroke::new(1.5_f32, t.interactive_normal));
                    }
                    ui.painter().galley(egui::pos2(b.right() + 10.0, row.center().y - label.size().y / 2.0), label, t.text_normal);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        l.trust = !l.trust;
                    }
                    ui.add_space(16.0);
                }
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let visit = egui::Button::new(RichText::new("Visit Site").font(crate::style::medium(14.0)).color(Color32::WHITE)).fill(Color32::from_rgb(0x58, 0x65, 0xf2)).rounding(8.0).min_size(vec2(96.0, 36.0));
                        go = ui.add(visit).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                        let cancel = egui::Button::new(RichText::new("Go Back").font(crate::style::medium(14.0)).color(t.header_primary)).fill(crate::style::overlay(0.12)).rounding(8.0).min_size(vec2(84.0, 36.0));
                        back |= ui.add(cancel).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                    });
                });
            });
        });
        if go {
            let Some(l) = self.leaving.take() else { return };
            if l.trust && !l.host.is_empty() && !self.prefs.trusted_domains.contains(&l.host) {
                self.prefs.trusted_domains.push(l.host.clone());
                self.save_prefs();
            }
            self.allowed_link = Some(l.url.clone());
            ctx.open_url(egui::OpenUrl::new_tab(l.url));
        } else if back {
            self.leaving = None;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn discord_links_go_where_discords_app_goes() {
        use discord::model::Id;
        assert_eq!(in_app("https://discord.com/channels/1/2/3"), Some(InApp::Channel { channel: Id(2), message: Some(Id(3)) }));
        assert_eq!(in_app("https://ptb.discord.com/channels/@me/5"), Some(InApp::Channel { channel: Id(5), message: None }));
        assert_eq!(in_app("https://discordapp.com/channels/7"), Some(InApp::Guild(Id(7))));
        assert_eq!(in_app("https://canary.discord.com/channels/@me"), Some(InApp::Home));
        assert_eq!(in_app("https://discord.com/events/8/9"), Some(InApp::Event { guild: Id(8), event: Id(9) }));
        assert_eq!(in_app("https://discord.com/channels/x/2"), None);
        assert_eq!(in_app("https://discord.com/channels/1/2/3/4"), None);
        assert_eq!(in_app("https://notdiscord.com/channels/1/2"), None);
        assert_eq!(in_app("https://discord.gg/abc"), None);
    }

    use super::*;

    #[test]
    fn hosts_and_subdomains() {
        assert_eq!(host("https://Support.Discord.com/hc").as_deref(), Some("support.discord.com"));
        assert!(under("support.discord.com", "discord.com"));
        assert!(!under("discord.com.evil.example", "discord.com"));
        assert!(!under("notdiscord.com", "discord.com"));
        assert_eq!(host("not a url"), None);
    }
}

