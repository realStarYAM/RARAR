//! RARAR pour Linux.

mod app;
mod compose;
mod drag;
mod engine;
mod extracted;
mod integration;
mod operation;
mod prefs;
mod request;
mod text;
mod theme;
mod tree;
mod views;

use std::cell::OnceCell;
use std::ffi::OsString;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use app::App;
use request::Request;

pub const ID: &str = "io.github.realstaryam.RARAR";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> glib::ExitCode {
    let options: Vec<OsString> = std::env::args_os().skip(1).collect();
    match options.first().and_then(|a| a.to_str()) {
        Some("--version") => {
            println!("RARAR {VERSION}");
            return glib::ExitCode::SUCCESS;
        }
        Some("--integrer") => return done(integration::install_from(&options[1..])),
        Some("--retirer") => return done(integration::remove()),
        _ => {}
    }
    prepare_appimage();
    // L'AppImage lance le programme sous un autre nom.
    glib::set_prgname(Some("rarar-gtk"));
    glib::set_application_name("RARAR");
    let application = adw::Application::builder()
        .application_id(ID)
        // Un deuxième lancement confie ses fichiers à la fenêtre déjà ouverte.
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    let app: Rc<OnceCell<Rc<App>>> = Rc::default();
    application.connect_startup(|application| {
        load_resources();
        set_shortcuts(application);
        extracted::remove_old();
        integration::refresh();
    });
    application.connect_command_line(move |application, line| {
        let app = app.get_or_init(|| App::new(application));
        let arguments: Vec<OsString> = line.arguments().into_iter().skip(1).collect();
        let folder = line.cwd().unwrap_or_else(glib::home_dir);
        app.window.present();
        app.handle(Request::parse(&arguments, &folder));
        glib::ExitCode::SUCCESS
    });
    application.connect_shutdown(|_| extracted::remove_mine());
    application.run()
}

/// L'AppImage apporte ses propres réglages GTK et son lecteur de SVG. Ils sont chargés ici, puis les
/// variables sont retirées : les apps ouvertes depuis RARAR ne doivent pas en hériter.
fn prepare_appimage() {
    let Some(share) = std::env::var_os("APPDIR").map(|d| std::path::PathBuf::from(d).join("usr/share/rarar")) else { return };
    if !share.is_dir() {
        return;
    }
    let variables = [("GSETTINGS_SCHEMA_DIR", "schemas"), ("GDK_PIXBUF_MODULE_FILE", "loaders.cache"), ("GIO_MODULE_DIR", "modules")];
    let before = variables.map(|(name, _)| (name, std::env::var_os(name)));
    // SAFETY: tout début du programme, avant GTK : il n'y a encore qu'un seul fil.
    unsafe {
        for (name, path) in variables {
            std::env::set_var(name, share.join(path));
        }
        gio::SettingsSchemaSource::default();
        gtk::gdk_pixbuf::Pixbuf::formats();
        let _ = gio::Vfs::default();
        for (name, value) in before {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
    }
}

fn done(result: std::io::Result<()>) -> glib::ExitCode {
    match result {
        Ok(()) => glib::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("RARAR : {e}");
            glib::ExitCode::FAILURE
        }
    }
}

fn load_resources() {
    let Some(display) = gdk::Display::default() else { return };
    let css = gtk::CssProvider::new();
    css.load_from_string(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    // Sans installation (TAR.GZ, AppImage), l'icône se trouve à côté du programme.
    if let Some(share) = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.parent()?.join("share/icons"))) {
        gtk::IconTheme::for_display(&display).add_search_path(share);
    }
    gtk::Window::set_default_icon_name(ID);
}

fn set_shortcuts(application: &adw::Application) {
    for (action, keys) in [
        ("win.open", "<Ctrl>o"),
        ("win.compress", "<Ctrl>n"),
        ("win.settings", "<Ctrl>comma"),
        ("win.back", "<Alt>Left"),
        ("window.close", "<Ctrl>q"),
        ("archive.extract-all", "<Ctrl>e"),
        ("archive.extract-all-to", "<Ctrl><Shift>e"),
        ("archive.test", "<Ctrl>t"),
        ("archive.search", "<Ctrl>f"),
        ("archive.up", "<Alt>Up"),
    ] {
        application.set_accels_for_action(action, &[keys]);
    }
}
