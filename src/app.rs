//! GTK 4 / libadwaita user interface.

use crate::color::{Calibration, Rgb};
use crate::config::Config;
use crate::device::{self, Device, OpenRgbStatus, Outcome};
use crate::openrgb;
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

const APP_ID: &str = "dev.rgbsync.RgbSync";

const PRESETS: [(&str, Rgb); 6] = [
    ("Warm orange", Rgb::new(0xff, 0x60, 0x10)),
    ("Sage", Rgb::new(0x70, 0xc0, 0x80)),
    ("Warm white", Rgb::new(0xff, 0xb0, 0x60)),
    ("Red", Rgb::new(0xff, 0x10, 0x00)),
    ("Blue", Rgb::new(0x10, 0x40, 0xff)),
    ("Purple", Rgb::new(0x80, 0x20, 0xff)),
];

const STYLE: &str = "
.swatch { min-width: 30px; min-height: 30px; padding: 0; border-radius: 50%;
          border: 2px solid alpha(currentColor, 0.15); }
.swatch.selected { outline: 3px solid alpha(currentColor, 0.85); outline-offset: 2px; }
.preview { min-height: 84px; border-radius: 16px; transition: background 200ms, box-shadow 200ms; }
";

/// Which devices a pending apply affects.
#[derive(Clone, PartialEq)]
enum Scope {
    All,
    Device(String),
}

impl Scope {
    fn merge(self, other: Scope) -> Scope {
        if self == other { self } else { Scope::All }
    }
}

struct Widgets {
    css: gtk::CssProvider,
    power: adw::SwitchRow,
    color: gtk::ColorDialogButton,
    swatches: Vec<gtk::Button>,
    devices: adw::PreferencesGroup,
    scan_spinner: adw::Spinner,
    openrgb: adw::SwitchRow,
    status: adw::ActionRow,
    apply_spinner: adw::Spinner,
}

/// Calibration controls of one device row.
struct Calibrator {
    device: Device,
    sliders: Rc<[gtk::Scale; 4]>,
    reset: adw::ButtonRow,
}

struct App {
    config: RefCell<Config>,
    devices: RefCell<Vec<Device>>,
    device_rows: RefCell<Vec<gtk::Widget>>,
    calibrators: RefCell<Vec<Calibrator>>,
    openrgb: Cell<OpenRgbStatus>,
    pending: RefCell<Option<Scope>>,
    apply_timer: RefCell<Option<glib::SourceId>>,
    applying: Cell<bool>,
    scanning: Cell<bool>,
    rescan_timer: RefCell<Option<glib::SourceId>>,
    /// Set while the UI is updated programmatically, so change handlers stay quiet.
    updating: Cell<bool>,
    /// Picks up changes made by another instance or by hand.
    config_monitor: RefCell<Option<gio::FileMonitor>>,
    w: Widgets,
}

pub fn run() -> ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(|gtk_app| match gtk_app.active_window() {
        Some(window) => window.present(),
        None => build_window(gtk_app),
    });
    if app.run_with_args::<&str>(&[]) == glib::ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn to_rgba(c: Rgb) -> gdk::RGBA {
    gdk::RGBA::new(f32::from(c.r) / 255.0, f32::from(c.g) / 255.0, f32::from(c.b) / 255.0, 1.0)
}

fn from_rgba(c: &gdk::RGBA) -> Rgb {
    let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgb::new(f(c.red()), f(c.green()), f(c.blue()))
}

fn flat_button(icon: &str, tooltip: &str) -> gtk::Button {
    gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build()
}

fn spinner() -> adw::Spinner {
    let s = adw::Spinner::new();
    s.set_visible(false);
    s
}

fn build_window(gtk_app: &adw::Application) {
    let config = Config::load();
    let page = adw::PreferencesPage::new();

    let preview = gtk::Box::builder().css_classes(["preview"]).name("preview").build();
    let group = adw::PreferencesGroup::new();
    group.add(&preview);
    page.add(&group);

    let group = adw::PreferencesGroup::new();
    let power = adw::SwitchRow::builder().title("Lighting").active(config.on).build();
    group.add(&power);

    let dialog = gtk::ColorDialog::builder().title("Choose colour").with_alpha(false).build();
    let color = gtk::ColorDialogButton::builder().dialog(&dialog).rgba(&to_rgba(config.color)).valign(gtk::Align::Center).build();
    let row = adw::ActionRow::builder().title("Colour").build();
    row.add_suffix(&color);
    row.set_activatable_widget(Some(&color));
    group.add(&row);

    let swatch_box = gtk::Box::builder().spacing(8).valign(gtk::Align::Center).build();
    let swatches: Vec<gtk::Button> = PRESETS
        .iter()
        .enumerate()
        .map(|(i, (name, _))| {
            let b = gtk::Button::builder().tooltip_text(*name).css_classes(["swatch"]).name(format!("swatch{i}")).build();
            swatch_box.append(&b);
            b
        })
        .collect();
    let row = adw::ActionRow::builder().title("Presets").build();
    row.add_suffix(&swatch_box);
    group.add(&row);
    page.add(&group);

    let devices = adw::PreferencesGroup::builder()
        .title("Devices")
        .description("Expand a device to calibrate it for the current colour")
        .build();
    let scan_spinner = spinner();
    let rescan = flat_button("view-refresh-symbolic", "Rescan devices");
    let header = gtk::Box::builder().spacing(6).build();
    header.append(&scan_spinner);
    header.append(&rescan);
    devices.set_header_suffix(Some(&header));
    page.add(&devices);

    let group = adw::PreferencesGroup::new();
    let openrgb_row = adw::SwitchRow::builder().title("More devices via OpenRGB").build();
    group.add(&openrgb_row);
    page.add(&group);

    let group = adw::PreferencesGroup::new();
    let status = adw::ActionRow::builder().title("Ready").build();
    let apply_spinner = spinner();
    let reapply = flat_button("media-playlist-repeat-symbolic", "Apply again");
    status.add_suffix(&apply_spinner);
    status.add_suffix(&reapply);
    group.add(&status);
    page.add(&group);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&page));
    let window = adw::ApplicationWindow::builder()
        .application(gtk_app)
        .title("RGB Sync")
        .default_width(460)
        .default_height(780)
        .content(&toolbar)
        .build();

    let css = gtk::CssProvider::new();
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }

    let app = Rc::new(App {
        config: RefCell::new(config),
        devices: RefCell::default(),
        device_rows: RefCell::default(),
        calibrators: RefCell::default(),
        openrgb: Cell::new(device::openrgb_status()),
        pending: RefCell::default(),
        apply_timer: RefCell::default(),
        applying: Cell::new(false),
        scanning: Cell::new(false),
        rescan_timer: RefCell::default(),
        updating: Cell::new(false),
        config_monitor: RefCell::default(),
        w: Widgets { css, power, color, swatches, devices, scan_spinner, openrgb: openrgb_row, status, apply_spinner },
    });
    app.connect_signals(&rescan, &reapply);
    app.watch_config();
    app.refresh_style();
    app.refresh_openrgb_row();
    window.present();
    app.rescan();
}

impl App {
    fn connect_signals(self: &Rc<Self>, rescan: &gtk::Button, reapply: &gtk::Button) {
        let app = self.clone();
        self.w.power.connect_active_notify(move |row| {
            if !app.updating.get() {
                app.config.borrow_mut().on = row.is_active();
                app.changed(Scope::All);
            }
        });

        let app = self.clone();
        self.w.color.connect_rgba_notify(move |button| {
            if !app.updating.get() {
                app.config.borrow_mut().color = from_rgba(&button.rgba());
                app.changed(Scope::All);
            }
        });

        for (button, &(_, color)) in self.w.swatches.iter().zip(&PRESETS) {
            let app = self.clone();
            button.connect_clicked(move |_| {
                {
                    let mut config = app.config.borrow_mut();
                    config.color = color;
                    config.on = true;
                }
                app.sync_controls();
                app.changed(Scope::All);
            });
        }

        let app = self.clone();
        self.w.openrgb.connect_active_notify(move |row| {
            if !app.updating.get() {
                app.set_openrgb_enabled(row.is_active());
            }
        });

        let app = self.clone();
        rescan.connect_clicked(move |_| app.rescan());

        let app = self.clone();
        reapply.connect_clicked(move |_| app.request_apply(Scope::All));
    }

    fn watch_config(self: &Rc<Self>) {
        let file = gio::File::for_path(Config::path());
        let Ok(monitor) = file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) else {
            return;
        };
        let app = self.clone();
        monitor.connect_changed(move |_, _, _, _| app.reload_config());
        self.config_monitor.replace(Some(monitor));
    }

    /// Adopts the config on disk if it differs from ours. Our own saves are ignored that way.
    fn reload_config(self: &Rc<Self>) {
        let Some(config) = Config::try_load() else { return };
        if config == *self.config.borrow() {
            return;
        }
        self.config.replace(config);
        self.sync_controls();
        self.refresh_style();
        self.rebuild_device_rows();
    }

    /// Updates the colour button and power switch from the config.
    fn sync_controls(&self) {
        let config = self.config.borrow();
        self.updating.set(true);
        self.w.color.set_rgba(&to_rgba(config.color));
        self.w.power.set_active(config.on);
        self.updating.set(false);
    }

    fn changed(self: &Rc<Self>, scope: Scope) {
        self.save();
        self.refresh_style();
        self.sync_calibration();
        self.request_apply(scope);
    }

    fn save(&self) {
        if let Err(e) = self.config.borrow().save() {
            self.w.status.set_title("Could not save settings");
            self.w.status.set_subtitle(&glib::markup_escape_text(&e.to_string()));
        }
    }

    fn refresh_style(&self) {
        let config = self.config.borrow();
        let rgb = |c: Rgb| format!("{}, {}, {}", c.r, c.g, c.b);
        let mut css = String::from(STYLE);
        if config.on {
            let c = rgb(config.color);
            css += &format!("#preview {{ background: rgb({c}); box-shadow: 0 0 36px rgba({c}, 0.6); }}\n");
        } else {
            css += "#preview { background: alpha(currentColor, 0.1); }\n";
        }
        for (i, (_, color)) in PRESETS.iter().enumerate() {
            css += &format!("#swatch{i} {{ background: rgb({}); }}\n", rgb(*color));
        }
        self.w.css.load_from_string(&css);

        for (button, (_, color)) in self.w.swatches.iter().zip(&PRESETS) {
            if config.on && *color == config.color {
                button.add_css_class("selected");
            } else {
                button.remove_css_class("selected");
            }
        }
        self.w.color.set_sensitive(config.on);
    }

    // Applying is debounced and never runs concurrently; requests made while
    // a run is in progress are merged and executed afterwards.

    fn request_apply(self: &Rc<Self>, scope: Scope) {
        let merged = match self.pending.take() {
            Some(pending) => pending.merge(scope),
            None => scope,
        };
        self.pending.replace(Some(merged));
        if self.apply_timer.borrow().is_none() {
            let app = self.clone();
            let id = glib::timeout_add_local_once(Duration::from_millis(80), move || {
                app.apply_timer.take();
                app.start_apply();
            });
            self.apply_timer.replace(Some(id));
        }
    }

    fn start_apply(self: &Rc<Self>) {
        if self.applying.get() {
            return;
        }
        let Some(scope) = self.pending.take() else { return };
        let config = self.config.borrow().clone();
        let targets: Vec<Device> = self
            .devices
            .borrow()
            .iter()
            .filter(|d| config.is_enabled(&d.id) && (scope == Scope::All || scope == Scope::Device(d.id.clone())))
            .cloned()
            .collect();

        self.applying.set(true);
        self.w.apply_spinner.set_visible(true);
        let app = self.clone();
        glib::spawn_future_local(async move {
            let outcomes = gio::spawn_blocking(move || device::apply(&targets, &config)).await.unwrap_or_default();
            app.applying.set(false);
            app.w.apply_spinner.set_visible(false);
            app.show_outcomes(&outcomes);
            if app.pending.borrow().is_some() {
                app.start_apply();
            }
        });
    }

    fn show_outcomes(&self, outcomes: &[Outcome]) {
        let failed: Vec<String> = outcomes
            .iter()
            .filter_map(|o| o.result.as_ref().err().map(|e| format!("{}: {e}", o.device)))
            .collect();
        let (title, subtitle) = match (outcomes.len(), failed.len()) {
            (0, _) => ("No devices selected".to_owned(), String::new()),
            (1, 0) => ("Applied".to_owned(), "1 device".to_owned()),
            (n, 0) => ("Applied".to_owned(), format!("{n} devices")),
            (n, f) => (format!("{f} of {n} failed"), failed.join("\n")),
        };
        self.w.status.set_title(&title);
        self.w.status.set_subtitle(&glib::markup_escape_text(&subtitle));
    }

    fn rescan(self: &Rc<Self>) {
        if self.scanning.replace(true) {
            return;
        }
        if let Some(id) = self.rescan_timer.take() {
            id.remove();
        }
        self.w.scan_spinner.set_visible(true);
        let app = self.clone();
        glib::spawn_future_local(async move {
            let (devices, status) =
                gio::spawn_blocking(device::discover).await.unwrap_or((Vec::new(), OpenRgbStatus::Disabled));
            app.scanning.set(false);
            app.w.scan_spinner.set_visible(false);

            let ids = |list: &[Device]| list.iter().map(|d| d.id.clone()).collect::<Vec<_>>();
            let list_changed = ids(&app.devices.borrow()) != ids(&devices);
            app.devices.replace(devices);
            app.openrgb.set(status);
            if list_changed || app.device_rows.borrow().is_empty() {
                app.rebuild_device_rows();
            }
            app.refresh_openrgb_row();

            if status == OpenRgbStatus::Starting {
                let again = app.clone();
                let id = glib::timeout_add_local_once(Duration::from_secs(2), move || {
                    again.rescan_timer.take();
                    again.rescan();
                });
                app.rescan_timer.replace(Some(id));
            }
        });
    }

    fn rebuild_device_rows(self: &Rc<Self>) {
        self.calibrators.borrow_mut().clear();
        for row in self.device_rows.take() {
            self.w.devices.remove(&row);
        }
        let devices = self.devices.borrow().clone();
        let rows: Vec<gtk::Widget> = if devices.is_empty() {
            let row = adw::ActionRow::builder()
                .title("No devices found")
                .subtitle("Connect a device and rescan")
                .build();
            vec![row.upcast()]
        } else {
            devices.iter().map(|d| self.device_row(d).upcast()).collect()
        };
        for row in &rows {
            self.w.devices.add(row);
        }
        self.device_rows.replace(rows);
    }

    fn device_row(self: &Rc<Self>, device: &Device) -> adw::ExpanderRow {
        let config = self.config.borrow();
        let row = adw::ExpanderRow::builder()
            .title(glib::markup_escape_text(&device.name))
            .subtitle(format!("{} · {}", device.kind.label(), device.source()))
            .build();
        row.add_prefix(&gtk::Image::from_icon_name(device.kind.icon()));

        let enabled = gtk::Switch::builder()
            .active(config.is_enabled(&device.id))
            .valign(gtk::Align::Center)
            .tooltip_text("Apply the colour to this device")
            .build();
        row.add_suffix(&enabled);
        let app = self.clone();
        let id = device.id.clone();
        enabled.connect_active_notify(move |switch| {
            {
                let mut config = app.config.borrow_mut();
                if switch.is_active() {
                    config.disabled.remove(&id);
                } else {
                    config.disabled.insert(id.clone());
                }
            }
            app.save();
            if switch.is_active() {
                app.request_apply(Scope::Device(id.clone()));
            }
        });

        let cal = config.calibration(device);
        let sliders: [gtk::Scale; 4] = [
            ("Red", cal.red, 0.0, 100.0),
            ("Green", cal.green, 0.0, 100.0),
            ("Blue", cal.blue, 0.0, 100.0),
            ("Saturation", cal.saturation, 50.0, 250.0),
        ]
        .map(|(title, value, min, max)| {
            let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, 1.0);
            scale.set_value(value * 100.0);
            scale.set_digits(0);
            scale.set_draw_value(true);
            scale.set_value_pos(gtk::PositionType::Left);
            scale.set_hexpand(true);
            scale.set_width_request(200);
            let slider_row = adw::ActionRow::builder().title(title).build();
            slider_row.add_suffix(&scale);
            row.add_row(&slider_row);
            scale
        });

        let reset = adw::ButtonRow::builder()
            .title("Reset this colour")
            .sensitive(config.is_calibrated(device))
            .build();
        row.add_row(&reset);

        let sliders = Rc::new(sliders);
        for scale in sliders.iter() {
            let (app, device, sliders, reset) = (self.clone(), device.clone(), sliders.clone(), reset.clone());
            scale.connect_value_changed(move |_| {
                if app.updating.get() {
                    return;
                }
                let [r, g, b, s] = sliders.each_ref().map(|s| s.value() / 100.0);
                let cal = Calibration { red: r, green: g, blue: b, saturation: s };
                app.config.borrow_mut().set_calibration(&device, cal);
                reset.set_sensitive(true);
                app.save();
                app.request_apply(Scope::Device(device.id.clone()));
            });
        }
        let (app, id) = (self.clone(), device.id.clone());
        let dev = device.clone();
        reset.connect_activated(move |_| {
            app.config.borrow_mut().reset_calibration(&dev);
            app.save();
            app.sync_calibration();
            app.request_apply(Scope::Device(id.clone()));
        });
        self.calibrators.borrow_mut().push(Calibrator { device: device.clone(), sliders, reset });
        row
    }

    /// Shows each device's calibration for the current colour.
    fn sync_calibration(&self) {
        let config = self.config.borrow();
        self.updating.set(true);
        for c in self.calibrators.borrow().iter() {
            let cal = config.calibration(&c.device);
            for (scale, value) in c.sliders.iter().zip([cal.red, cal.green, cal.blue, cal.saturation]) {
                scale.set_value(value * 100.0);
            }
            c.reset.set_sensitive(config.is_calibrated(&c.device));
        }
        self.updating.set(false);
    }

    fn refresh_openrgb_row(&self) {
        let status = self.openrgb.get();
        let extra = self.devices.borrow().iter().filter(|d| d.source() == "OpenRGB").count();
        let subtitle = match status {
            OpenRgbStatus::NotInstalled => "Install the openrgb package to enable".to_owned(),
            OpenRgbStatus::Disabled => "Off – built-in drivers only".to_owned(),
            OpenRgbStatus::Starting => "Starting and detecting devices…".to_owned(),
            OpenRgbStatus::Ready if extra == 1 => "Active – 1 additional device".to_owned(),
            OpenRgbStatus::Ready => format!("Active – {extra} additional devices"),
        };
        self.w.openrgb.set_subtitle(&subtitle);
        self.w.openrgb.set_sensitive(status != OpenRgbStatus::NotInstalled);
        self.updating.set(true);
        self.w.openrgb.set_active(matches!(status, OpenRgbStatus::Starting | OpenRgbStatus::Ready));
        self.updating.set(false);
    }

    fn set_openrgb_enabled(self: &Rc<Self>, enabled: bool) {
        self.w.openrgb.set_sensitive(false);
        self.w.openrgb.set_subtitle(if enabled { "Starting…" } else { "Stopping…" });
        let app = self.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || openrgb::set_service_enabled(enabled))
                .await
                .unwrap_or_else(|_| Err(std::io::Error::other("systemctl failed")));
            match result {
                Ok(()) => {
                    app.openrgb.set(if enabled { OpenRgbStatus::Starting } else { OpenRgbStatus::Disabled });
                    app.refresh_openrgb_row();
                    app.rescan();
                }
                Err(e) => {
                    app.openrgb.set(device::openrgb_status());
                    app.refresh_openrgb_row();
                    app.w.openrgb.set_subtitle(&glib::markup_escape_text(&e.to_string()));
                }
            }
        });
    }
}
