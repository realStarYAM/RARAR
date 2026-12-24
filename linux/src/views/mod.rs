//! Les écrans de l'app, et les petits éléments qu'ils partagent.

pub mod archive;
pub mod compose;
pub mod home;
pub mod settings;

use std::path::Path;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

/// Le logo de l'app Mac, sans y toucher.
pub fn logo() -> Option<gdk::Texture> {
    const LOGO: &[u8] = include_bytes!("../../../macos/RARAR/Assets.xcassets/Logo.imageset/Logo.png");
    gdk::Texture::from_bytes(&glib::Bytes::from_static(LOGO)).ok()
}

/// Nom affiché au survol, et lu par le lecteur d'écran.
pub fn label_of(widget: &impl IsA<gtk::Widget>, label: &str) {
    let widget = widget.upcast_ref::<gtk::Widget>();
    widget.set_tooltip_text(Some(label));
    widget.update_property(&[gtk::accessible::Property::Label(label)]);
}

pub fn icon_button(icon: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::builder().icon_name(icon).valign(gtk::Align::Center).css_classes(["flat"]).build();
    label_of(&button, label);
    button
}

pub fn labelled_button(icon: &str, label: &str) -> gtk::Button {
    gtk::Button::builder().child(&adw::ButtonContent::builder().icon_name(icon).label(label).build()).build()
}

pub fn hint(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).wrap(true).css_classes(["caption", "dim-label"]).build()
}

/// L'icône et la description d'un type de fichier, d'après son nom seulement.
pub fn type_of(name: &str, is_folder: bool) -> (gio::Icon, String) {
    let content = match is_folder {
        true => glib::GString::from("inode/directory"),
        false => gio::content_type_guess(Some(Path::new(name)), None::<&[u8]>).0,
    };
    (gio::content_type_get_icon(&content), gio::content_type_get_description(&content).into())
}
