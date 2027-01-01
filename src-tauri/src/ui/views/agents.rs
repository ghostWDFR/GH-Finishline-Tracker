//! Agents: how to connect them, what they may read, and what they did.

use super::super::icons;
use super::super::kit::*;
use super::super::meta;
use super::super::motion;
use super::super::store::{Load, Store};
use super::super::theme::{c, fade};
use super::super::tr::{plural, tr, trf};
use super::super::Memo;
use super::settings::{act, entered, in_line, named, note};
use crate::agent_log::{Day, Entry};
use crate::commands;
use egui::{pos2, vec2, Align, Align2, Frame, Id, Key, Layout, Margin, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Default)]
enum Client {
    #[default]
    Claude,
    Codex,
    Json,
}

/// A repository of a project.
struct Repo {
    project: String,
    label: String,
    open: bool,
}

#[derive(Default)]
pub struct Agents {
    client: Client,
    /// The command line instead of the MCP tools.
    rules_cli: bool,
    /// STDIO needs no server, so it is offered first until the HTTP server is running.
    http: Option<bool>,
    /// What is typed in the field of the port, until the server takes it.
    port: Option<String>,
    ask_token: bool,
    busy: super::settings::Flag,
    repos: Memo<Vec<Repo>>,
    days: Load<Vec<Day>>,
    log: LogWindow,
}

impl Agents {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store) {
        let sub = tr("Connect Claude Code, Codex or any MCP client. Agents edit workspace records and can only read the repositories you share.");
        page(ui, tr("Agents"), sub, |_| {}, |ui| {
            let wide = ui.available_width();
            if wide >= 960.0 {
                cols_of(ui, &[wide - 400.0, 380.0], 20.0, |ui, i| {
                    ui.spacing_mut().item_spacing.y = 20.0;
                    if i == 0 {
                        self.connect(ui, s)
                    } else {
                        self.watch(ui, s)
                    }
                });
            } else {
                ui.spacing_mut().item_spacing.y = 20.0;
                self.connect(ui, s);
                self.watch(ui, s);
            }
        });
        if self.ask_token {
            self.token_window(ui, s);
        }
        self.log.show(ui, s, self.days.ok().map(Vec::as_slice).unwrap_or_default());
    }

    fn connect(&mut self, ui: &mut Ui, s: &mut Store) {
        let token = s.mcp["token"].as_str().unwrap_or("").to_string();
        // Only its ends are ever drawn.
        let masked = match (token.get(..4), token.len().checked_sub(4).and_then(|n| token.get(n..))) {
            (Some(a), Some(b)) if token.len() > 12 => format!("{a}{}{b}", "•".repeat(12)),
            _ => "•".repeat(12),
        };
        self.server(ui, s, &token, &masked);

        let exe = s.mcp["exe"].as_str().unwrap_or("finishline").replace('\\', "/");
        let url = s.mcp["url"].as_str().unwrap_or("http://127.0.0.1:7419/mcp").to_string();
        named(ui, None, tr("Connect a client"), |_| {}, |ui| {
            let http = self.http.unwrap_or(s.mcp_running());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
                let clients = [(Client::Claude, "Claude Code".into(), None), (Client::Codex, "Codex".into(), None), (Client::Json, tr("Other (JSON)").into(), None)];
                if let Some(v) = segmented(ui, "client", self.client, &clients, false) {
                    self.client = v;
                }
                if let Some(v) = segmented(ui, "transport", http, &[(true, tr("HTTP address").into(), None), (false, tr("STDIO (no app needed)").into(), None)], true) {
                    self.http = Some(v);
                }
            });
            let (text, about) = setup(self.client, http, &url, &exe, if token.is_empty() { "<token>" } else { &token });
            let about = if !http {
                about.to_string()
            } else if token.is_empty() {
                tr("Start the server first: that creates your access token.").to_string()
            } else if !s.mcp_running() {
                trf("{text} The server is off now: start it above.", &[("text", &about)])
            } else {
                trf("{text} The token is drawn masked; Copy takes the whole text.", &[("text", &about)])
            };
            let shown = if token.is_empty() { text.clone() } else { text.replace(&token, &masked) };
            snippet(ui, &text, &shown, &about, true);
        });

        named(ui, None, tr("Rules for agents working in parallel"), |_| {}, |ui| {
            ui.add(t(tr("Several agents or subagents on one workspace: paste this into your CLAUDE.md or AGENTS.md, so each one claims a task before working on it and no two work on the same task.")).muted().wrap());
            if let Some(v) = segmented(ui, "rules", self.rules_cli, &[(false, tr("MCP tools").into(), None), (true, tr("Command line").into(), None)], true) {
                self.rules_cli = v;
            }
            let text = if self.rules_cli { RULES_CLI.replace("{exe}", &exe) } else { RULES_MCP.to_string() };
            snippet(ui, &text, &text, tr("The text is in English: agents read it."), false);
        });

        named(ui, None, tr("Things to ask your agent"), |_| {}, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for text in [
                tr("Use the finishline MCP server. Review every active project: read its repository (read-only), update progress, next_action and last_reviewed, append a log entry, then write a priority review report."),
                tr("Use finishline to find TODO/FIXME markers in my P1 project's repository and propose tasks for the important ones. Don't create duplicates."),
                tr("Use finishline: which tasks look stale or duplicated? Write a report with confirmed findings and recommendations."),
            ] {
                Frame::new().fill(fade(c().bg, 0.5)).stroke(Stroke::new(1.0, c().line_soft)).corner_radius(12).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                    let side = copy_width(ui, tr("Copy"), true);
                    let wide = ui.available_width();
                    cols_of(ui, &[wide - side - 12.0, side], 12.0, |ui, i| {
                        if i == 0 {
                            ui.add(t(text).muted().wrap().select());
                        } else {
                            copy_btn(ui, text, tr("Copy"), true);
                        }
                    });
                });
            }
        });

        named(ui, None, tr("Tools the agent gets"), |_| {}, |ui| {
            let n = if ui.available_width() >= 560.0 { 2 } else { 1 };
            for pair in TOOLS.chunks(n) {
                cols(ui, n, 32.0, |ui, i| {
                    let Some((name, tools)) = pair.get(i) else { return };
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    label(ui, name());
                    ui.horizontal_wrapped(|ui| {
                        for (tool, writes) in tools.iter() {
                            let text = t(*tool).size(11.0).mono().color(if *writes { c().accent } else { c().muted });
                            let (rect, _) = ui.allocate_exact_size(vec2(text.width(ui) + 12.0, 21.0), Sense::hover());
                            ui.painter().rect_stroke(rect, 6, Stroke::new(1.0, if *writes { fade(c().accent, 0.35) } else { c().line }), StrokeKind::Inside);
                            text.paint(ui, rect.center(), Align2::CENTER_CENTER, f32::INFINITY);
                        }
                    });
                });
            }
            note(ui, tr("Amber tools write to workspace files. Every write keeps unknown fields and the Markdown body, and refuses to overwrite a newer version of a file."));
        });
    }

    /// The address of the server, its token and its port.
    fn server(&mut self, ui: &mut Ui, s: &mut Store, token: &str, masked: &str) {
        let running = s.mcp_running();
        let error = s.mcp["error"].as_str().map(str::to_string);
        let url = s.mcp["url"].as_str().unwrap_or("").to_string();
        let port_now = s.mcp["port"].as_u64().unwrap_or(7419).to_string();
        panel(ui, 24.0, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 12.0);
            let (color, said) = if running {
                (c().ok, tr("HTTP server is running"))
            } else if error.is_some() {
                (c().p1, tr("HTTP server could not start"))
            } else {
                (c().faint, tr("HTTP server is off"))
            };
            let local = t(tr("Local only · 127.0.0.1 · access token · no account, no cloud")).size(12.0).faint();
            let one_line = ui.available_width() > local.width(ui) + t(said).width(ui) + 40.0;
            row_ends(
                ui,
                20.0,
                |ui| {
                    if running {
                        dot_live(ui, color);
                    } else {
                        dot(ui, color);
                    }
                    ui.add(t(said).color(if running { c().ok } else { c().muted }));
                },
                |ui| {
                    if one_line {
                        ui.add(local.clone());
                    }
                },
            );
            if !one_line {
                ui.add(local);
            }
            row_ends(
                ui,
                46.0,
                |ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
                    ui.painter().rect(rect, 12, c().bg, Stroke::new(1.0, c().line), StrokeKind::Inside);
                    let mut inner = ui.new_child(UiBuilder::new().max_rect(rect.shrink2(vec2(16.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
                    inner.add(t(&url).size(17.0).mono().select());
                },
                |ui| copy_btn(ui, &url, tr("Copy address"), false),
            );
            if let Some(e) = &error {
                ui.add(t(trf("{error}. Choose another port below.", &[("error", e)])).color(c().p1).wrap());
            } else if !running {
                ui.add(t(tr("The server starts only when you start it. A client on this computer can use STDIO instead, which needs no server; see \"Connect a client\" below.")).muted().wrap());
            }
            if !token.is_empty() {
                row_ends(
                    ui,
                    38.0,
                    |ui| {
                        icon(ui, icons::KEY_ROUND, 15.0, c().muted);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.add(t(masked).mono());
                            ui.add(t(tr("Access token. Every request must carry it; the commands below already do.")).size(12.0).faint());
                        });
                    },
                    |ui| {
                        if btn(tr("New token")).small().ghost().enabled(!self.busy.busy()).clicked(ui) {
                            self.ask_token = true;
                        }
                        copy_btn(ui, token, tr("Copy token"), true);
                    },
                );
            }
            ui.add_space(4.0);
            label(ui, tr("Port"));
            ui.add_space(-6.0);
            in_line(ui, 34.0, |ui| {
                let mut text = self.port.clone().unwrap_or_else(|| port_now.clone());
                let r = field(&mut text, "").width(112.0).show(ui);
                if r.changed() {
                    text.retain(|c| c.is_ascii_digit());
                    self.port = Some(text.clone());
                }
                let port: Option<u16> = text.parse().ok().filter(|p| *p >= 1024);
                let ready = port.is_some() && !self.busy.busy();
                if btn(if running { tr("Restart") } else { tr("Start server") }).enabled(ready).clicked(ui) || (ready && entered(ui, &r)) {
                    self.configure(s, true, port.unwrap_or(7419));
                }
                if running && btn(tr("Stop")).ghost().enabled(!self.busy.busy()).clicked(ui) {
                    self.configure(s, false, port_now.parse().unwrap_or(7419));
                }
            });
        });
    }

    fn configure(&mut self, s: &Store, on: bool, port: u16) {
        let flag = self.busy.start();
        self.port = None;
        s.run(
            move |core| commands::mcp_configure(core, on, port),
            move |s, out| {
                flag.end(false);
                s.refresh_info();
                match out {
                    Err(e) => s.error(e),
                    Ok(v) => match v["error"].as_str() {
                        Some(e) => s.error(e),
                        None if on => s.ok(trf("MCP server listening on port {port}", &[("port", &v["port"])])),
                        None => s.ok(tr("MCP server stopped")),
                    },
                }
            },
        );
    }

    fn token_window(&mut self, ui: &Ui, s: &mut Store) {
        let (mut yes, mut no) = (false, false);
        let open = modal(ui.ctx(), "new-token", tr("Create a new access token?"), 640.0, |ui| {
            ui.add(t(tr("Clients that use the current token are refused until you put the new one into their configuration.")).muted().wrap());
            foot(ui, |ui| {
                yes = btn(tr("Create new token")).primary().clicked(ui) || space(ui);
                no = btn(tr("Keep the current token")).ghost().clicked(ui);
                space_hint(ui, false);
            });
        });
        self.ask_token = open && !yes && !no;
        if yes {
            act(s, commands::mcp_new_token, |s, _| s.ok(tr("New access token created. Update the configuration of your clients.")));
        }
    }

    /// What agents may read, and what they did.
    fn watch(&mut self, ui: &mut Ui, s: &mut Store) {
        let snap = s.snap();
        let approved = &s.settings.approved_repos;
        let repos = self.repos.get((snap.rev, approved), || {
            let open: HashSet<String> = approved.iter().map(|r| meta::norm_repo(r)).collect();
            snap.of("project")
                .flat_map(|p| meta::project_repos(p).into_iter().map(|r| Repo { project: p.id.clone(), label: meta::repo_label(p, r), open: open.contains(&meta::norm_repo(r)) }).collect::<Vec<_>>())
                .collect()
        });
        named(ui, None, tr("Read access"), |_| {}, |ui| {
            let (n, all) = (repos.iter().filter(|r| r.open).count(), repos.len());
            let small = |v: &str| t(v).size(12.0).mono().muted();
            rich(
                ui,
                "Agents can read {n} of {total} linked repositories. They can never write to them, run builds or scripts, or read {env}/key files and {git} internals. Agents can add a repository, but it stays unreadable until you allow it.",
                t("").muted(),
                &[("n", t(n.to_string())), ("total", t(all.to_string()).muted()), ("env", small(".env")), ("git", small(".git"))],
            );
            rows(ui, all, 26.0, |ui, i, rect| {
                let r = &repos[i];
                row_ends(
                    ui,
                    rect.height(),
                    |ui| {
                        icon(ui, icons::SHIELD_CHECK, 14.0, if r.open { c().ok } else { c().faint });
                        ui.add(t(&r.label).color(if r.open { c().text } else { c().faint }).hide(s.hidden(Some(&r.project))));
                    },
                    |ui| {
                        ui.add(t(if r.open { tr("read-only") } else { tr("hidden") }).size(12.0).faint());
                    },
                );
            });
        });
        self.logs(ui, s);
        named(ui, Some(icons::RADIO), tr("Live activity"), |_| {}, |ui| {
            if s.activity.is_empty() {
                ui.add(t(tr("Tool calls from connected agents appear here as they happen.")).faint().wrap());
                return;
            }
            egui::ScrollArea::vertical().id_salt("activity").min_scrolled_height(500.0).max_height(500.0).auto_shrink([false, true]).show(ui, |ui| {
                rows(ui, s.activity.len().min(80), 42.0, |ui, i, rect| {
                    let a = &s.activity[i];
                    let hide = s.activity_hidden(a);
                    let mark = Rect::from_center_size(pos2(rect.left() + 7.0, rect.top() + 12.0), Vec2::splat(13.0));
                    let color = if !a.ok { c().p1 } else if a.write { c().accent } else { c().faint };
                    icon_at(ui.painter(), if a.write { icons::PEN_LINE } else { icons::EYE }, mark, color);
                    let (x, y) = (rect.left() + 24.0, rect.top() + 12.0);
                    let time = t(a.time.get(11..19).unwrap_or("")).size(11.0).faint().paint(ui, pos2(rect.right(), y), Align2::RIGHT_CENTER, 80.0);
                    let tool = t(&a.tool).size(12.0).mono().color(if a.ok { c().text } else { c().p1 }).hide(hide).paint(ui, pos2(x, y), Align2::LEFT_CENTER, time.left() - x - 8.0);
                    t(&a.agent).size(11.0).muted().hide(hide).paint(ui, pos2(tool.right() + 8.0, y), Align2::LEFT_CENTER, (time.left() - tool.right() - 16.0).max(0.0));
                    t(&a.summary).size(12.0).faint().hide(hide).paint(ui, pos2(x, rect.top() + 29.0), Align2::LEFT_CENTER, rect.right() - x);
                });
            });
        });
    }

    /// The latest days of the agent log; each opens its log.
    fn logs(&mut self, ui: &mut Ui, s: &mut Store) {
        let latest = s.activity.front().map(|a| a.time.as_str()).unwrap_or("");
        let days = self.days.get(s, &format!("{} {latest}", s.snap().root), commands::agent_log_days);
        let days: Option<Vec<Day>> = days.map(|d| d.as_ref().map(|d| d.iter().take(5).cloned().collect()).unwrap_or_default());
        let first = days.as_ref().and_then(|d| d.first()).map(|d| d.date.clone());
        let mut open = None;
        let actions = |ui: &mut Ui| {
            if first.is_some() && btn(tr("Open logs")).small().ghost().clicked(ui) {
                open = first;
            }
        };
        let clicked = named(ui, Some(icons::SCROLL_TEXT), tr("Agent logs"), actions, |ui| {
            let mut open = None;
            match days {
                None => {
                    spinner(ui, 16.0);
                }
                Some(d) if d.is_empty() => {
                    ui.add(t(tr("Every tool call of an agent is written to the workspace, one file per day in Logs/Agents. The days appear here.")).faint().wrap());
                }
                Some(days) => {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for d in days {
                        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
                        let wide = rect.expand2(vec2(8.0, 0.0));
                        if r.hovered() {
                            ui.painter().rect_filled(wide, 8, fade(c().hover, 0.6));
                        }
                        focus_ring(ui, &r, wide, 8);
                        t(day_label(&d.date)).paint(ui, pos2(rect.left(), rect.top() + 14.0), Align2::LEFT_CENTER, rect.width());
                        // Counts from the right end: errors, changes, calls.
                        let (mut x, y) = (rect.right(), rect.top() + 33.0);
                        for (n, text, color) in [(d.errors, plural(d.errors, "error"), c().p1), (d.writes, plural(d.writes, "change"), c().accent), (usize::MAX, plural(d.calls, "call"), c().faint)] {
                            if n > 0 {
                                let text = if n == usize::MAX { text } else { format!(" · {text}") };
                                x = t(text).size(11.0).color(color).paint(ui, pos2(x, y), Align2::RIGHT_CENTER, f32::INFINITY).left();
                            }
                        }
                        t(d.agents.join(", ")).size(12.0).muted().paint(ui, pos2(rect.left(), y), Align2::LEFT_CENTER, x - rect.left() - 8.0);
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &d.date));
                        if r.clicked() {
                            open = Some(d.date);
                        }
                    }
                }
            }
            open
        });
        if let Some(date) = open.or(clicked) {
            self.log.open(date);
        }
    }
}

/// How a client is connected: the text to paste, and what to do with it.
fn setup(client: Client, http: bool, url: &str, exe: &str, token: &str) -> (String, &'static str) {
    let pretty = |v: Value| serde_json::to_string_pretty(&v).unwrap_or_default();
    match (client, http) {
        (Client::Claude, true) => (format!("claude mcp add --transport http --scope user finishline {url} --header \"Authorization: Bearer {token}\""), tr("Run once in a terminal. Works while GH Finishline Tracker is open.")),
        (Client::Claude, false) => (format!("claude mcp add --scope user finishline -- \"{exe}\" --mcp-stdio"), tr("Claude Code starts the server itself; the app does not need to be open.")),
        (Client::Codex, true) => (
            format!("# ~/.codex/config.toml\n[mcp_servers.finishline]\nurl = \"{url}\"\nhttp_headers = {{ \"Authorization\" = \"Bearer {token}\" }}"),
            tr("Add to Codex's config.toml. Works while GH Finishline Tracker is open."),
        ),
        (Client::Codex, false) => (format!("# ~/.codex/config.toml\n[mcp_servers.finishline]\ncommand = \"{exe}\"\nargs = [\"--mcp-stdio\"]"), tr("Codex starts the server itself; the app does not need to be open.")),
        (Client::Json, true) => (
            pretty(json!({"mcpServers": {"finishline": {"type": "http", "url": url, "headers": {"Authorization": format!("Bearer {token}")}}}})),
            tr("For .mcp.json or any client that accepts the standard JSON format."),
        ),
        (Client::Json, false) => (pretty(json!({"mcpServers": {"finishline": {"command": exe, "args": ["--mcp-stdio"]}}})), tr("STDIO variant: the client launches GH Finishline Tracker in server mode.")),
    }
}

/// Text to copy. `shown` is what is drawn: the access token is drawn masked. `beside`: the text keeps
/// clear of the button; one that starts with a short heading does not have to.
fn snippet(ui: &mut Ui, text: &str, shown: &str, about: &str, beside: bool) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let side = copy_width(ui, tr("Copy"), true);
        let out = Frame::new().fill(c().bg).stroke(Stroke::new(1.0, c().line)).corner_radius(12).inner_margin(Margin { left: 16, right: if beside { (side + 20.0).min(127.0) as i8 } else { 16 }, top: 12, bottom: 12 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let text_of = t(shown).size(12.0).mono().line(19.0).wrap();
            ui.add(if shown == text { text_of.select() } else { text_of });
        });
        let at = Rect::from_min_size(pos2(out.response.rect.right() - 8.0 - side, out.response.rect.top() + 8.0), vec2(side, 28.0));
        copy_btn(&mut ui.new_child(UiBuilder::new().id_salt("copy").max_rect(at).layout(Layout::top_down(Align::LEFT))), text, tr("Copy"), true);
        note(ui, about);
    });
}

fn copy_look(label: &str, done: bool, small: bool) -> Btn {
    let b = if done { btn(tr("Copied")).icon(icons::CHECK) } else { btn(label).icon(icons::COPY) };
    if small {
        b.small()
    } else {
        b.primary()
    }
}

/// It keeps its width while it says "Copied".
fn copy_width(ui: &Ui, label: &str, small: bool) -> f32 {
    copy_look(label, false, small).width(ui).max(copy_look(label, true, small).width(ui)).max(92.0).ceil()
}

fn copy_btn(ui: &mut Ui, text: &str, label: &str, small: bool) {
    // The text itself is not kept: it can hold the access token.
    let (id, mark) = (Id::unique("copied"), egui::util::hash(text));
    let now = ui.input(|i| i.time);
    let done = ui.data(|d| d.get_temp::<(u64, f64)>(id)).is_some_and(|(m, at)| m == mark && now - at < 1.6);
    let size = vec2(copy_width(ui, label, small), if small { 28.0 } else { 34.0 });
    ui.allocate_ui_with_layout(size, Layout::top_down(Align::LEFT), |ui| {
        if copy_look(label, done, small).full().clicked(ui) {
            ui.ctx().copy_text(text.to_string());
            ui.data_mut(|d| d.insert_temp(id, (mark, now)));
            ui.ctx().request_repaint_after_secs(1.65);
        }
    });
}

// ---------------------------------------------------------------- the agent log

/// "Today", "Yesterday" or "Mon, Dec 7 · 07.12.2026".
fn day_label(date: &str) -> String {
    use chrono::Datelike;
    let Some(d) = meta::day(date) else { return date.to_string() };
    let now = meta::today();
    match (now - d).num_days() {
        0 => tr("Today").into(),
        1 => tr("Yesterday").into(),
        _ => {
            let words = if d.year() == now.year() { meta::month_day(d) } else { meta::month_day_year(d) };
            meta::with_num(&format!("{}, {words}", meta::weekday(d.weekday().num_days_from_monday() as usize)), d)
        }
    }
}

fn transport_label(s: &str) -> String {
    match s {
        "http" => "HTTP".into(),
        "stdio" => "STDIO".into(),
        "cli" => tr("Command line").into(),
        "cli-app" => tr("Command line, through the program").into(),
        "rules" => tr("Rules").into(),
        _ => s.into(),
    }
}

/// The piece of work a call belongs to: the label of its claim, or the key of a claim without one.
fn work_of(e: &Entry) -> &str {
    let some = |v: &'_ Option<String>| v.as_deref().filter(|s| !s.is_empty()).is_some();
    if some(&e.label) {
        e.label.as_deref().unwrap_or("")
    } else {
        e.claim.as_deref().unwrap_or("")
    }
}

/// The full name a command was run under (`FINISHLINE_AGENT`, e.g. `claude/backend-1`), when it
/// says more than the short agent name. The names MCP clients give themselves stay in the tooltip.
fn full_name(e: &Entry) -> &str {
    // What the command line writes when it recognised the agent by its environment, not by a name.
    const GUESSED: [&str; 2] = ["claude-code", "codex"];
    let client = e.client.as_deref().unwrap_or("");
    if e.transport.starts_with("cli") && !client.eq_ignore_ascii_case(&e.agent) && !GUESSED.contains(&client) {
        client
    } else {
        ""
    }
}

fn args_of(e: &Entry) -> String {
    let one = |(k, v): (&String, &Value)| match v {
        Value::String(s) => format!("{k}={s}"),
        v => format!("{k}={v}"),
    };
    e.args.iter().filter(|(k, _)| *k != "claim").map(one).collect::<Vec<_>>().join("  ")
}

/// What the lists above the log are made of, and which calls they leave, newest first.
#[derive(Default)]
struct Filtered {
    agents: Vec<String>,
    works: Vec<String>,
    shown: Vec<usize>,
}

/// One day of the log: who called what, and what changed in the workspace.
#[derive(Default)]
struct LogWindow {
    open: bool,
    date: String,
    day: Load<Vec<Entry>>,
    agent: String,
    /// One piece of work: the label of a claim, or its key when it has none.
    work: String,
    changes_only: bool,
    filtered: Memo<Filtered>,
    /// Heights of the calls on the list: a guess until a call was drawn. Only the calls on screen
    /// are laid out, and a day can hold thousands.
    tall: Vec<f32>,
    tall_for: u64,
}

impl LogWindow {
    fn open(&mut self, date: String) {
        if self.date != date {
            self.day.clear();
            (self.agent, self.work) = Default::default();
        }
        (self.open, self.date) = (true, date);
    }

    fn show(&mut self, ui: &Ui, s: &Store, days: &[Day]) {
        let ctx = ui.ctx().clone();
        let k = motion::toggle(&ctx, Id::unique("agent-log"), self.open, 0.22);
        if k <= 0.0 {
            return;
        }
        let typing = ctx.text_edit_focused() || egui::Popup::is_any_open(&ctx);
        if !typing && self.open && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.open = false;
        }
        let latest = s.activity.front().map(|a| a.time.as_str()).unwrap_or("").to_string();
        let date = self.date.clone();
        let failed = self.day.get(s, &format!("{} {date} {latest}", s.snap().root), move |core| commands::agent_log_day(core, date)).and_then(|r| r.as_ref().err()).cloned();
        let none = Vec::new();
        let entries = self.day.ok().unwrap_or(&none);
        let key = egui::util::hash((&self.date, &latest, self.day.loading(), entries.len(), &self.agent, &self.work, self.changes_only));
        let list = self.filtered.get(key, || filter(entries, &self.agent, &self.work, self.changes_only));
        let inside = drawer(&ctx, k, 680.0, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            Frame::new().inner_margin(Margin { left: 20, right: 14, top: 12, bottom: 12 }).show(ui, |ui| {
                row_ends(
                    ui,
                    28.0,
                    |ui| {
                        icon(ui, icons::SCROLL_TEXT, 16.0, c().muted);
                        ui.add(h(tr("Agent log"), 16.0));
                    },
                    |ui| {
                        if icon_btn(ui, icons::X, tr("Close")).clicked() {
                            self.open = false;
                        }
                        ui.add(t(format!("Logs/Agents/{}.jsonl", self.date)).size(12.0).faint());
                    },
                );
            });
            line(ui);
            let mut pick_day = None;
            Frame::new().inner_margin(Margin::symmetric(20, 12)).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    let dates: Vec<Opt> = days.iter().map(|d| opt(&d.date, day_label(&d.date)).hint(d.calls.to_string())).collect();
                    pick_day = select(ui, 200.0, &self.date, &dates);
                    let named = |all: &str, list: &[String]| std::iter::once(opt("", all)).chain(list.iter().map(|v| opt(v, v))).collect::<Vec<_>>();
                    if let Some(v) = select(ui, 170.0, &self.agent, &named(tr("All agents"), &list.agents)) {
                        self.agent = v;
                    }
                    if !list.works.is_empty() {
                        if let Some(v) = select(ui, 170.0, &self.work, &named(tr("All claims"), &list.works)) {
                            self.work = v;
                        }
                    }
                    if let Some(v) = segmented(ui, "show", self.changes_only, &[(false, tr("All calls").into(), None), (true, tr("Changes only").into(), None)], false) {
                        self.changes_only = v;
                    }
                    ui.add(t(plural(list.shown.len(), "call")).size(12.0).faint());
                });
            });
            let say = |ui: &mut Ui, text: T| {
                Frame::new().inner_margin(Margin::symmetric(24, 8)).show(ui, |ui| ui.add(text.wrap()));
            };
            match (self.day.ok(), &failed) {
                (None, None) => {
                    Frame::new().inner_margin(Margin::symmetric(24, 8)).show(ui, |ui| spinner(ui, 16.0));
                }
                (_, Some(e)) => say(ui, t(trf("The log could not be read: {error}", &[("error", e)])).color(c().p1)),
                (Some(all), _) if list.shown.is_empty() => say(ui, t(if all.is_empty() { tr("Nothing was logged on this day.") } else { tr("No calls match the filter.") }).faint()),
                (Some(all), _) => {
                    let wide = ui.available_width() - 24.0;
                    let fresh = egui::util::hash((key, wide as i32));
                    if self.tall_for != fresh || self.tall.len() != list.shown.len() {
                        self.tall_for = fresh;
                        self.tall = list.shown.iter().map(|i| guess(&all[*i], wide - 48.0)).collect();
                    }
                    let tall = &mut self.tall;
                    scroll(ui, ("log", &self.date), |ui| {
                        let sum: f32 = tall.iter().sum();
                        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), sum + 16.0), Sense::hover());
                        let clip = ui.clip_rect();
                        let mut y = area.top();
                        for (n, i) in list.shown.iter().enumerate() {
                            if y > clip.bottom() {
                                break;
                            }
                            let rect = Rect::from_min_size(pos2(area.left() + 12.0, y), vec2(wide, tall[n]));
                            y = rect.bottom();
                            if rect.bottom() < clip.top() {
                                continue;
                            }
                            if ui.rect_contains_pointer(rect) {
                                ui.painter().rect_filled(rect, 8, fade(c().hover, 0.4));
                            }
                            let e = &all[*i];
                            let hide = s.settings.anonymous_mode && s.log_hidden(&serde_json::to_string(e).unwrap_or_default());
                            let inner = Rect::from_min_max(rect.min + vec2(12.0, 8.0), pos2(rect.right() - 12.0, f32::INFINITY));
                            let mut row = ui.new_child(UiBuilder::new().id_salt(("call", *i)).max_rect(inner).layout(Layout::top_down(Align::LEFT)));
                            call(&mut row, e, hide);
                            let now = row.min_rect().height() + 16.0;
                            if (now - tall[n]).abs() > 0.5 {
                                tall[n] = now;
                                ui.ctx().request_repaint();
                            }
                        }
                    });
                }
            }
            if let Some(d) = pick_day {
                self.agent.clear();
                self.work.clear();
                self.date = d;
            }
        });
        self.open &= inside;
    }
}

fn filter(all: &[Entry], agent: &str, work: &str, changes_only: bool) -> Filtered {
    let once = |list: &mut Vec<String>, v: &str| {
        if !v.is_empty() && !list.iter().any(|x| x == v) {
            list.push(v.to_string());
        }
    };
    let mut out = Filtered::default();
    for (i, e) in all.iter().enumerate() {
        once(&mut out.agents, &e.agent);
        once(&mut out.works, work_of(e));
        if (agent.is_empty() || e.agent == agent) && (work.is_empty() || work_of(e) == work) && (!changes_only || (e.write && e.ok)) {
            out.shown.push(i);
        }
    }
    out.shown.reverse();
    out
}

/// About how tall a call is, from how long its texts are.
fn guess(e: &Entry, wide: f32) -> f32 {
    let lines = |n: usize, each: f32| (n as f32 * each / wide.max(100.0)).ceil();
    let args: usize = e.args.iter().filter(|(k, _)| *k != "claim").map(|(k, v)| k.len() + 3 + v.as_str().map_or_else(|| v.to_string().len(), |s| s.chars().count())).sum();
    let small = |s: &String| lines(s.chars().count(), 6.2) * 18.0 + 2.0;
    38.0 + lines(args, 6.7) * 17.0 + e.changes.iter().map(small).sum::<f32>() + e.error.iter().map(small).sum::<f32>()
}

fn call(ui: &mut Ui, e: &Entry, hide: bool) {
    ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
    let (mark, color) = if !e.ok {
        (icons::CIRCLE_ALERT, c().p1)
    } else if e.write {
        (icons::PEN_LINE, c().accent)
    } else {
        (icons::EYE, c().faint)
    };
    row_ends(
        ui,
        22.0,
        |ui| {
            icon(ui, mark, 13.0, color);
            ui.add_space(2.0);
            ui.add(t(&e.tool).size(12.0).mono().color(if e.ok { c().text } else { c().p1 }).hide(hide));
            chip_of(ui, None, t(&e.agent).size(12.0).w(500.0).hide(hide), c().muted);
            if !full_name(e).is_empty() {
                ui.add(t(full_name(e)).size(11.0).mono().muted().hide(hide));
            }
            if !work_of(e).is_empty() {
                let text = t(work_of(e)).size(11.0).mono().muted().hide(hide);
                let (rect, r) = ui.allocate_exact_size(vec2((text.width(ui) + 12.0).min(ui.available_width()), 18.0), Sense::hover());
                ui.painter().rect_filled(rect, 4, c().raised);
                text.paint(ui, pos2(rect.left() + 6.0, rect.center().y), Align2::LEFT_CENTER, rect.width() - 10.0);
                if let (Some(key), false) = (&e.claim, hide) {
                    r.tip(trf("Claim key: {key}", &[("key", key)]));
                }
            }
            let r = ui.add(t(transport_label(&e.transport)).size(11.0).faint().hide(hide));
            if let (Some(client), false) = (&e.client, hide) {
                r.tip(trf("Client: {client}", &[("client", client)]));
            }
        },
        |ui| {
            ui.add(t(e.time.get(11..19).unwrap_or("")).size(11.0).faint());
        },
    );
    let args = args_of(e);
    Frame::new().inner_margin(Margin { left: 23, ..Default::default() }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if !args.is_empty() {
            ui.add(t(args).size(11.0).mono().faint().wrap().hide(hide));
        }
        for text in &e.changes {
            ui.add(t(text).size(12.0).color(c().accent).wrap().hide(hide));
        }
        if let Some(text) = &e.error {
            ui.add(t(text).size(12.0).color(c().p1).wrap().hide(hide));
        }
    });
}

// ---------------------------------------------------------------- texts for agents

/// Rules for agents that work on one workspace at the same time (claim_task). Agents read them, so
/// they stay English; they name no folder, project or tool of the owner.
const RULES_MCP: &str = r##"## Working in parallel on the GH Finishline Tracker workspace

Several agents and subagents may work on this workspace at the same time (finishline MCP server).

- Take work with `next_task` (pass a short `label`; a subagent uses its own, e.g.
  `backend-1`). It gives the most important ready task, already claimed for you and in progress,
  with its claim key. `task: null` means nothing is ready: stop and say so.
- To work on a task you were given by name, claim it with `claim_task` (its `id` and your
  `label`). If it is refused, the task is taken: do not work on it.
- Pass the claim key as `claim` with every `update_task`, `move_task` and `archive_task` of
  that task. Each use extends the claim by 30 minutes; a claim unused for 30 minutes runs out.
- When your work on the task is finished, set it to `review` (the owner checks it and sets
  `done`) with the key, then call `release_task`.
- Pass `expected_version` from your last read when you change a record. If the change is refused
  as a conflict, read the record again and redo the change.
- A subagent given a task by its parent works with the parent's claim key, or claims the task
  itself with its own label."##;

/// The same through the command line; `{exe}` is this program.
const RULES_CLI: &str = r##"## Working in parallel on the GH Finishline Tracker workspace

Several agents and subagents may work on this workspace at the same time, through the command
line of GH Finishline Tracker: `"{exe}" --cli <command> [options]`.

- `--cli help` lists the commands; `--cli help <command>` explains one and its options.
- Run every command with `FINISHLINE_AGENT=<agent>/<label>` (e.g. `claude/backend-1`), so the
  agent log tells subagents apart.
- Take work with `--cli next_task --label <label>`: it prints the most important ready task,
  already claimed for you and in progress, with the key in `claim`. `"task": null` means
  nothing is ready: stop and say so.
- To work on a task you were given by name: `--cli claim_task --id <task> --label <label>`. If
  it is refused, the task is taken: do not work on it.
- Pass `--claim <key>` with every `update_task`, `move_task` and `archive_task` of that task,
  e.g. `--cli update_task --id <task> --claim <key> --status review`. Each use extends the claim
  by 30 minutes; a claim unused for 30 minutes runs out.
- When your work on the task is finished, set it to review (the owner checks it and sets done),
  then release it: `--cli release_task --id <task> --claim <key>`.
- Pass `--expected_version` from your last read when you change a record; after a conflict,
  read the record again and redo the change.
- Exit codes: 0 done (JSON on stdout); 1 refused or failed (`{"error": …}` on stderr, e.g. the
  task is claimed by another agent: take another task); 2 the command line is wrong."##;

/// The tools by what they work on; `true`: the tool writes to the workspace.
type Group = (fn() -> &'static str, &'static [(&'static str, bool)]);
const TOOLS: [Group; 9] = [
    (|| tr("Workspace"), &[("get_workspace_info", false), ("get_schema", false), ("search_workspace", false), ("get_record", false)]),
    (|| tr("Projects"), &[("list_projects", false), ("get_project", false), ("get_project_summary", false), ("create_project", true), ("update_project", true)]),
    (|| tr("Tasks"), &[("list_tasks", false), ("get_task", false), ("create_task", true), ("update_task", true), ("move_task", true), ("archive_task", true), ("next_task", true), ("claim_task", true), ("release_task", true), ("list_task_groups", false), ("get_task_group", false), ("create_task_group", true), ("update_task_group", true), ("move_task_group", true), ("delete_task_group", true)]),
    (|| tr("Subscriptions"), &[("list_subscriptions", false), ("get_subscription_summary", false), ("get_subscription_spending", false), ("create_subscription", true), ("update_subscription", true)]),
    (|| tr("Income"), &[("list_income", false), ("get_income_summary", false), ("create_income", true), ("update_income", true)]),
    (|| tr("Expenses"), &[("list_expenses", false), ("get_expense_summary", false), ("create_expense", true), ("update_expense", true)]),
    (|| tr("Documentation"), &[("search_documentation", false), ("read_document", false), ("list_project_documents", false)]),
    (|| tr("Repositories"), &[("link_repository", true), ("rename_repository", true), ("list_repositories", false), ("get_repository_status", false), ("get_recent_commits", false), ("get_commit", false), ("get_repository_diff", false), ("list_repository_files", false), ("read_repository_file", false), ("search_repository", false), ("find_todo_markers", false)]),
    (|| tr("Reports"), &[("create_report", true), ("archive_report", true), ("delete_report", true), ("list_reports", false)]),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The page lists the tools agents really get: all of them, and no others.
    #[test]
    fn every_tool_is_listed() {
        let real: std::collections::BTreeSet<String> = crate::mcp::tools::definitions().iter().filter_map(|d| d["name"].as_str().map(str::to_string)).collect();
        let listed: std::collections::BTreeSet<String> = TOOLS.iter().flat_map(|(_, l)| l.iter().map(|(n, _)| n.to_string())).collect();
        assert_eq!(real, listed);
    }

    #[test]
    fn log_lines() {
        let e = |client: &str, transport: &str| -> Entry {
            serde_json::from_value(json!({"time": "2027-01-01T10:00:00", "agent": "Claude", "client": client, "transport": transport, "tool": "x", "ok": true, "write": false, "claim": "k1", "args": {"id": "a", "claim": "k1", "n": 2}})).unwrap()
        };
        assert_eq!(full_name(&e("claude/backend-1", "cli")), "claude/backend-1");
        assert_eq!(full_name(&e("claude-code", "cli")), "");
        assert_eq!(full_name(&e("claude/backend-1", "http")), "");
        assert_eq!(work_of(&e("", "cli")), "k1");
        assert_eq!(args_of(&e("", "cli")), "id=a  n=2");
    }
}
