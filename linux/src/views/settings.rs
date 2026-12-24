//! Réglages, à propos et licences.

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::app::App;
use crate::integration;
use crate::prefs::Theme;

const THEMES: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];

pub fn show(app: &Rc<App>) {
    let prefs = app.prefs.borrow().clone();
    let theme = adw::ComboRow::builder()
        .title("Thème")
        .model(&gtk::StringList::new(&["Comme le système", "Clair", "Sombre"]))
        .selected(THEMES.iter().position(|&t| t == prefs.theme).unwrap_or(0) as u32)
        .build();
    theme.connect_selected_notify(glib::clone!(
        #[weak]
        app,
        move |row| {
            app.change_prefs(|p| p.theme = THEMES[(row.selected() as usize).min(2)]);
            app.apply_theme();
        }
    ));
    let appearance = adw::PreferencesGroup::builder().title("Apparence").build();
    appearance.add(&theme);

    let on_open = adw::ComboRow::builder()
        .title("Ouvrir une archive par double-clic")
        .model(&gtk::StringList::new(&["Montre son contenu", "L’extrait aussitôt"]))
        .selected(u32::from(prefs.extract_on_open))
        .build();
    on_open.connect_selected_notify(glib::clone!(
        #[weak]
        app,
        move |row| app.change_prefs(|p| p.extract_on_open = row.selected() == 1)
    ));
    let junk = adw::SwitchRow::builder()
        .title("Écarter les fichiers de service")
        .subtitle("Comme Thumbs.db et .DS_Store")
        .active(prefs.exclude_junk)
        .build();
    junk.connect_active_notify(glib::clone!(
        #[weak]
        app,
        move |row| app.change_prefs(|p| p.exclude_junk = row.is_active())
    ));
    let reveal = adw::SwitchRow::builder().title("Afficher le résultat dans son dossier à la fin").active(prefs.reveal_when_done).build();
    reveal.connect_active_notify(glib::clone!(
        #[weak]
        app,
        move |row| app.change_prefs(|p| p.reveal_when_done = row.is_active())
    ));
    let archives = adw::PreferencesGroup::builder()
        .title("Archives")
        .description("RARAR n’écrase jamais rien : si un élément existe déjà, le nouveau est numéroté.")
        .build();
    archives.add(&on_open);
    archives.add(&junk);
    archives.add(&reveal);

    let page = adw::PreferencesPage::new();
    page.add(&appearance);
    page.add(&archives);
    // Un paquet installé par le système apporte déjà ses menus.
    if !integration::is_provided_by_system() {
        let row = adw::SwitchRow::builder()
            .title("Menu RARAR dans le gestionnaire de fichiers")
            .subtitle("Et RARAR dans le menu des applications. Redémarrer le gestionnaire de fichiers pour voir le changement.")
            .active(integration::is_installed())
            .build();
        row.connect_active_notify(glib::clone!(
            #[weak]
            app,
            move |row| {
                let result = if row.is_active() { integration::install() } else { integration::remove() };
                if let Err(e) = result {
                    row.set_active(integration::is_installed());
                    glib::spawn_future_local(app.show_error("Le menu n’a pas pu être modifié".into(), e.to_string()));
                }
            }
        ));
        let system = adw::PreferencesGroup::builder().title("Intégration").build();
        system.add(&row);
        page.add(&system);
    }
    let dialog = adw::PreferencesDialog::builder().title("Réglages").build();
    dialog.add(&page);
    dialog.present(Some(&app.window));
}

pub fn show_about(app: &Rc<App>) {
    let dialog = adw::AboutDialog::builder()
        .application_name("RARAR")
        .application_icon(crate::ID)
        .version(crate::VERSION)
        .developer_name("Rodrigue & Adel")
        .comments("Deux amis, une compression.")
        .website("https://github.com/realStarYAM/RARAR")
        .issue_url("https://github.com/realStarYAM/RARAR/issues")
        .build();
    dialog.present(Some(&app.window));
}

pub fn show_licenses(app: &Rc<App>) {
    let view = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::WordChar)
        .left_margin(16)
        .right_margin(16)
        .top_margin(12)
        .bottom_margin(12)
        .build();
    view.buffer().set_text(include_str!("../../Licences.txt"));
    let content = adw::ToolbarView::builder().content(&gtk::ScrolledWindow::builder().child(&view).build()).build();
    content.add_top_bar(&adw::HeaderBar::new());
    let dialog =
        adw::Dialog::builder().title("Licences et crédits").content_width(760).content_height(620).child(&content).build();
    dialog.present(Some(&app.window));
}
