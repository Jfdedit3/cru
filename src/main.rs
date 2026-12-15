use std::{
    fs,
    path::PathBuf,
    sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex},
    thread,
};

use directories::ProjectDirs;
use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Layout, RichText, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use tao::{event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoop}, window::WindowBuilder};
use wry::WebViewBuilder;

const ORANGE: Color32 = Color32::from_rgb(244, 117, 33);
const BG: Color32 = Color32::from_rgb(16, 16, 19);
const PANEL: Color32 = Color32::from_rgb(26, 26, 31);
const MUTED: Color32 = Color32::from_rgb(157, 157, 168);

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
struct Config {
    #[serde(rename = "homeUrl")]
    home_url: String,
    #[serde(rename = "allowedDomains")]
    allowed_domains: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            home_url: "https://www.crunchyroll.com/".into(),
            allowed_domains: vec!["crunchyroll.com".into()],
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
struct SavedState {
    last_url: Option<String>,
}

fn config_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config.json")
}

fn state_path() -> PathBuf {
    ProjectDirs::from("com", "Cru", "Cru")
        .map(|dirs| dirs.data_dir().join("state.json"))
        .unwrap_or_else(|| PathBuf::from("state.json"))
}

fn user_config_path() -> PathBuf {
    ProjectDirs::from("com", "Cru", "Cru")
        .map(|dirs| dirs.config_dir().join("config.json"))
        .unwrap_or_else(|| PathBuf::from("config.json"))
}

fn read_config() -> Config {
    fs::read_to_string(user_config_path()).ok()
        .or_else(|| fs::read_to_string(config_path()).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn read_state() -> SavedState {
    fs::read_to_string(state_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_state(url: &str) {
    let path = state_path();
    if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }
    let temp = path.with_extension("tmp");
    if let Ok(data) = serde_json::to_vec_pretty(&SavedState { last_url: Some(url.to_owned()) }) {
        if fs::write(&temp, data).is_ok() { let _ = fs::rename(temp, path); }
    }
}

fn allowed_url(url: &str, domains: &[String]) -> bool {
    let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else { return false };
    let host = rest.split(['/', '?', '#', ':']).next().unwrap_or("").to_lowercase();
    !host.is_empty() && domains.iter().any(|domain| {
        let domain = domain.to_lowercase();
        host == domain || host.ends_with(&format!(".{domain}"))
    })
}

fn launch_site(config: Config, start_url: String, is_open: Arc<AtomicBool>) {
    if is_open.swap(true, Ordering::SeqCst) { return; }
    thread::spawn(move || {
        let result = run_browser(config, start_url);
        if let Err(error) = result { eprintln!("WebView error: {error}"); }
        is_open.store(false, Ordering::SeqCst);
    });
}

fn run_browser(config: Config, start_url: String) -> wry::Result<()> {
    let domains = config.allowed_domains.clone();
    let last_url = Arc::new(Mutex::new(start_url.clone()));
    let url_for_navigation = last_url.clone();
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Crunchyroll")
        .with_inner_size(tao::dpi::LogicalSize::new(1360.0, 850.0))
        .build(&event_loop)
        .expect("create Crunchyroll window");

    let _webview = WebViewBuilder::new()
        .with_url(&start_url)
        .with_navigation_handler(move |url| {
            let allowed = allowed_url(&url, &domains);
            if allowed {
                if let Ok(mut current) = url_for_navigation.lock() { *current = url; }
            }
            allowed
        })
        .with_new_window_req_handler({
            let domains = config.allowed_domains.clone();
            move |url| allowed_url(&url, &domains)
        })
        .build(&window)?;

    let _ = event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            if let Ok(url) = last_url.lock() { save_state(&url); }
            *control_flow = ControlFlow::Exit;
        }
    });
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Page { Home, Settings }

struct CruApp {
    config: Config,
    page: Page,
    browser_open: Arc<AtomicBool>,
    status: String,
}

impl CruApp {
    fn new() -> Self {
        Self {
            config: read_config(),
            page: Page::Home,
            browser_open: Arc::new(AtomicBool::new(false)),
            status: "Prêt à ouvrir Crunchyroll".into(),
        }
    }

    fn open_crunchyroll(&mut self, resume: bool) {
        let saved = read_state().last_url.unwrap_or_else(|| self.config.home_url.clone());
        let url = if resume && allowed_url(&saved, &self.config.allowed_domains) {
            saved
        } else {
            self.config.home_url.clone()
        };
        if !allowed_url(&url, &self.config.allowed_domains) {
            self.status = "L’adresse d’accueil n’est pas autorisée par la liste de domaines.".into();
            return;
        }
        if self.browser_open.load(Ordering::SeqCst) {
            self.status = "La fenêtre Crunchyroll est déjà ouverte.".into();
            return;
        }
        self.status = "Ouverture de Crunchyroll…".into();
        launch_site(self.config.clone(), url, self.browser_open.clone());
    }

    fn save_config(&mut self) {
        if self.config.allowed_domains.is_empty()
            || !allowed_url(&self.config.home_url, &self.config.allowed_domains)
        {
            self.status = "L’adresse d’accueil doit utiliser un domaine de la liste autorisée.".into();
            return;
        }
        let path = user_config_path();
        if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }
        match serde_json::to_vec_pretty(&self.config) {
            Ok(data) => match fs::write(path, data) {
                Ok(()) => self.status = "Paramètres enregistrés.".into(),
                Err(error) => self.status = format!("Échec de l’enregistrement : {error}"),
            },
            Err(error) => self.status = format!("Configuration invalide : {error}"),
        }
    }
}

impl eframe::App for CruApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        if !self.browser_open.load(Ordering::SeqCst) && self.status == "Ouverture de Crunchyroll…" {
            self.status = "Prêt à ouvrir Crunchyroll".into();
        }
        ctx.set_visuals(egui::Visuals::dark());
        let mut visuals = ctx.style().visuals.clone();
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        visuals.widgets.active.bg_fill = ORANGE;
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(255, 139, 66);
        ctx.set_visuals(visuals);

        egui::SidePanel::left("sidebar")
            .exact_width(212.0)
            .frame(egui::Frame::new().fill(Color32::from_rgb(21, 21, 25)).inner_margin(egui::Margin::same(18)))
            .show(ctx, |ui| {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("CR").size(21.0).strong().color(Color32::WHITE));
                    ui.label(RichText::new("CRUNCHYROLL").size(14.0).strong().color(ORANGE));
                });
                ui.label(RichText::new("DESKTOP").size(10.0).color(MUTED));
                ui.add_space(32.0);
                nav_item(ui, "⌂", "Accueil", self.page == Page::Home, || self.page = Page::Home);
                ui.add_space(6.0);
                nav_item(ui, "⚙", "Paramètres", self.page == Page::Settings, || self.page = Page::Settings);
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(RichText::new("Client communautaire").size(11.0).color(MUTED));
                    ui.add_space(5.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.label(RichText::new("v0.1.0 · Rust + egui").size(10.0).color(MUTED));
                });
            });

        egui::TopBottomPanel::top("topbar")
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(26, 15)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if self.page == Page::Home { "Accueil" } else { "Paramètres" }).size(18.0).strong().color(Color32::WHITE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("↗ Ouvrir le site").clicked() { self.open_crunchyroll(false); }
                    });
                });
            });

        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::same(28))).show(ctx, |ui| {
            match self.page {
                Page::Home => self.home_page(ui),
                Page::Settings => self.settings_page(ui),
            }
        });
        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(26, 9)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let open = self.browser_open.load(Ordering::SeqCst);
                    ui.colored_label(if open { ORANGE } else { Color32::from_rgb(99, 185, 132) }, "●");
                    ui.label(RichText::new(if open { "Fenêtre Crunchyroll ouverte" } else { &self.status }).size(11.0).color(MUTED));
                });
            });
    }
}

impl CruApp {
    fn home_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(18.0);
        ui.label(RichText::new("Votre anime,\nà portée de clic.").font(FontId::proportional(36.0)).strong().color(Color32::WHITE));
        ui.add_space(12.0);
        ui.label(RichText::new("Retrouvez Crunchyroll dans une fenêtre dédiée, avec une interface de bureau native.").size(14.0).color(MUTED));
        ui.add_space(28.0);

        egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(14)).stroke(Stroke::new(1.0, Color32::from_gray(46))).inner_margin(egui::Margin::same(24)).show(ui, |ui| {
            ui.set_max_width(710.0);
            ui.label(RichText::new("CONTINUER À REGARDER").size(11.0).strong().color(ORANGE));
            ui.add_space(8.0);
            ui.label(RichText::new("Reprenez votre session Crunchyroll").size(20.0).strong().color(Color32::WHITE));
            ui.add_space(6.0);
            ui.label(RichText::new("La dernière adresse visitée est enregistrée localement pour faciliter la reprise.").size(13.0).color(MUTED));
            ui.add_space(19.0);
            ui.horizontal(|ui| {
                if primary_button(ui, "Reprendre la session").clicked() { self.open_crunchyroll(true); }
                ui.add_space(9.0);
                if ui.button("Aller à l’accueil").clicked() { self.open_crunchyroll(false); }
            });
        });

        ui.add_space(20.0);
        ui.horizontal(|ui| {
            info_card(ui, "INTERFACE", "Native et personnalisable", "Les contrôles de l’application sont dessinés en Rust avec egui.");
            ui.add_space(12.0);
            info_card(ui, "CONFIDENTIALITÉ", "Données locales", "Seule l’adresse de reprise est sauvegardée sur cet appareil.");
        });
        ui.add_space(12.0);
        ui.label(RichText::new("Le lecteur Crunchyroll s’ouvre dans une fenêtre WebView2 séparée. La lecture DRM dépend du support disponible sur le système.").size(11.0).color(MUTED));
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(7.0);
        ui.label(RichText::new("Préférences").size(27.0).strong().color(Color32::WHITE));
        ui.add_space(5.0);
        ui.label(RichText::new("Configurez l’adresse d’accueil et les domaines autorisés.").size(13.0).color(MUTED));
        ui.add_space(22.0);
        egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, Color32::from_gray(46))).inner_margin(egui::Margin::same(20)).show(ui, |ui| {
            ui.set_max_width(700.0);
            ui.label(RichText::new("Adresse d’accueil").strong().color(Color32::WHITE));
            ui.add_space(5.0);
            ui.text_edit_singleline(&mut self.config.home_url);
            ui.add_space(17.0);
            ui.label(RichText::new("Domaines autorisés (un par ligne)").strong().color(Color32::WHITE));
            ui.add_space(5.0);
            let mut domains = self.config.allowed_domains.join("\n");
            if ui.add(egui::TextEdit::multiline(&mut domains).desired_rows(5).desired_width(f32::INFINITY)).changed() {
                self.config.allowed_domains = domains.lines().map(str::trim).filter(|s| !s.is_empty()).map(str::to_lowercase).collect();
            }
            ui.add_space(18.0);
            if primary_button(ui, "Enregistrer les paramètres").clicked() { self.save_config(); }
        });
        ui.add_space(12.0);
        ui.label(RichText::new("Les navigations hors de cette liste sont bloquées. Les domaines doivent être des noms d’hôte, par exemple crunchyroll.com.").size(11.0).color(MUTED));
    }
}

fn nav_item(ui: &mut egui::Ui, icon: &str, label: &str, selected: bool, action: impl FnOnce()) {
    let fill = if selected { Color32::from_rgb(56, 38, 29) } else { Color32::TRANSPARENT };
    let text_color = if selected { ORANGE } else { Color32::from_rgb(202, 202, 210) };
    let response = egui::Frame::new().fill(fill).corner_radius(CornerRadius::same(7)).inner_margin(egui::Margin::symmetric(10, 9)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon).size(16.0).color(text_color));
            ui.add_space(8.0);
            ui.label(RichText::new(label).size(13.0).color(text_color));
        });
    });
    if ui.interact(response.response.rect, response.response.id, egui::Sense::click()).clicked() { action(); }
}

fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(label).strong().color(Color32::WHITE)).fill(ORANGE).corner_radius(CornerRadius::same(7)).min_size(Vec2::new(0.0, 38.0)))
}

fn info_card(ui: &mut egui::Ui, eyebrow: &str, title: &str, body: &str) {
    egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(12)).stroke(Stroke::new(1.0, Color32::from_gray(46))).inner_margin(egui::Margin::same(16)).show(ui, |ui| {
        ui.set_min_width(240.0);
        ui.label(RichText::new(eyebrow).size(10.0).strong().color(ORANGE));
        ui.add_space(5.0);
        ui.label(RichText::new(title).size(14.0).strong().color(Color32::WHITE));
        ui.add_space(4.0);
        ui.label(RichText::new(body).size(11.0).color(MUTED));
    });
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 720.0])
            .with_min_inner_size([820.0, 580.0])
            .with_title("Cru · Crunchyroll Desktop"),
        ..Default::default()
    };
    eframe::run_native("Cru · Crunchyroll Desktop", options, Box::new(|_cc| Ok(Box::new(CruApp::new()))))
}
