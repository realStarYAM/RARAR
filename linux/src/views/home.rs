//! L'accueil : déposer, ouvrir ou compresser.

use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use super::{hint, labelled_button, logo, type_of};
use crate::app::App;

pub struct HomeView {
    pub root: gtk::ScrolledWindow,
    card: gtk::Box,
    headline: gtk::Label,
}

const HEADLINE: &str = "Déposer une archive ou des fichiers";

impl HomeView {
    pub fn new(app: &Rc<App>) -> Rc<Self> {
        let arrow = |icon: &str, side: &str| {
            gtk::Image::builder().icon_name(icon).pixel_size(28).css_classes(["fleche", side]).build()
        };
        let brand = gtk::Box::builder().spacing(30).halign(gtk::Align::Center).build();
        brand.append(&arrow("go-next-symbolic", "gauche"));
        let picture = gtk::Image::builder().pixel_size(112).build();
        picture.set_paintable(logo().as_ref());
        brand.append(&picture);
        brand.append(&arrow("go-previous-symbolic", "droite"));

        let headline = gtk::Label::builder()
            .label(HEADLINE)
            .wrap(true)
            .justify(gtk::Justification::Center)
            .css_classes(["title-2"])
            .build();
        let about = gtk::Label::builder()
            .label("RARAR ouvre les archives RAR, ZIP, 7z, TAR, GZ et ZST,\net compresse tout le reste.")
            .wrap(true)
            .justify(gtk::Justification::Center)
            .css_classes(["dim-label"])
            .build();

        let open = labelled_button("document-open-symbolic", "Ouvrir une archive");
        open.set_action_name(Some("win.open"));
        open.add_css_class("suggested-action");
        let menu = gio::Menu::new();
        menu.append(Some("Des fichiers…"), Some("win.compress"));
        menu.append(Some("Un dossier…"), Some("win.compress-folder"));
        let compress = gtk::MenuButton::builder()
            .child(&adw::ButtonContent::builder().icon_name("package-x-generic-symbolic").label("Compresser").build())
            .always_show_arrow(true)
            .menu_model(&menu)
            .css_classes(["habille"])
            .build();
        compress.update_property(&[gtk::accessible::Property::Label("Compresser")]);
        let buttons = gtk::Box::builder().spacing(12).halign(gtk::Align::Center).homogeneous(true).build();
        buttons.append(&open);
        buttons.append(&compress);

        let card = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(18)
            .css_classes(["card", "accueil"])
            .build();
        card.append(&brand);
        card.append(&headline);
        card.append(&about);
        card.append(&buttons);

        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(24)
            .valign(gtk::Align::Center)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(12)
            .margin_end(12)
            .build();
        column.append(&card);
        if let Some(recents) = recents(app) {
            column.append(&recents);
        }
        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&adw::Clamp::builder().maximum_size(560).child(&column).build())
            .build();
        Rc::new(Self { root, card, headline })
    }

    /// Les deux flèches du logo se resserrent quand des fichiers arrivent.
    pub fn set_targeted(&self, targeted: bool) {
        if targeted {
            self.card.add_css_class("vise");
        } else {
            self.card.remove_css_class("vise");
        }
        self.headline.set_text(if targeted { "Relâcher pour continuer" } else { HEADLINE });
    }
}

fn recents(app: &Rc<App>) -> Option<gtk::Box> {
    let paths: Vec<PathBuf> = app.prefs.borrow().recents.iter().map(PathBuf::from).filter(|p| p.is_file()).take(3).collect();
    if paths.is_empty() {
        return None;
    }
    let line = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).build();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let content = gtk::Box::builder().spacing(8).build();
        content.append(&gtk::Image::from_gicon(&type_of(&name, false).0));
        content.append(
            &gtk::Label::builder().label(&name).ellipsize(gtk::pango::EllipsizeMode::Middle).max_width_chars(16).build(),
        );
        let button = gtk::Button::builder().child(&content).css_classes(["habille"]).tooltip_text(path.to_string_lossy()).build();
        button.update_property(&[gtk::accessible::Property::Label(&name)]);
        button.connect_clicked(glib::clone!(
            #[weak]
            app,
            move |_| {
                glib::spawn_future_local(app.open(path.clone()));
            }
        ));
        line.append(&button);
    }
    let group = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
    group.append(&hint("Récentes"));
    group.append(&line);
    Some(group)
}
