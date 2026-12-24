//! Préparer une archive : son contenu et ses réglages.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use rarar_core::{ArchiveFormat, CompressionLevel};

use super::{hint, icon_button, type_of};
use crate::app::App;
use crate::compose::Compose;
use crate::text;

/// Au-delà, les éléments sont résumés en une ligne : des milliers de lignes ralentiraient la fenêtre.
const SHOWN: usize = 100;

const LEVELS: [CompressionLevel; 4] =
    [CompressionLevel::Store, CompressionLevel::Fast, CompressionLevel::Normal, CompressionLevel::Maximum];

pub struct ComposeView {
    pub root: adw::ToolbarView,
    pub compose: RefCell<Compose>,
    /// Taille de chaque élément, une fois mesurée.
    sizes: RefCell<std::collections::HashMap<PathBuf, u64>>,
    contents: adw::PreferencesGroup,
    list: gtk::ListBox,
    format: adw::ComboRow,
    destination: adw::ActionRow,
    encryption: adw::PreferencesGroup,
    password: adw::PasswordEntryRow,
    confirmation: adw::PasswordEntryRow,
    create: gtk::Button,
    problem: gtk::Label,
}

impl ComposeView {
    pub fn new(app: &Rc<App>, compose: Compose) -> Rc<Self> {
        let files = icon_button("document-new-symbolic", "Ajouter des fichiers");
        files.set_action_name(Some("win.compress"));
        let folder = icon_button("folder-new-symbolic", "Ajouter un dossier");
        folder.set_action_name(Some("win.compress-folder"));
        let add = gtk::Box::builder().spacing(4).build();
        add.append(&files);
        add.append(&folder);
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
        list.set_placeholder(Some(
            &gtk::Label::builder()
                .label("Déposer ici ce qui doit aller dans l’archive.")
                .margin_top(24)
                .margin_bottom(24)
                .css_classes(["dim-label"])
                .build(),
        ));
        let contents = adw::PreferencesGroup::builder().title("Contenu").header_suffix(&add).build();
        contents.add(&list);

        let name = adw::EntryRow::builder().title("Nom").text(&compose.name).build();
        let format = adw::ComboRow::builder().title("Format").model(&gtk::StringList::new(&["ZIP", "7z"])).build();
        format.set_selected(u32::from(compose.format == ArchiveFormat::SevenZ));
        let level = adw::ComboRow::builder()
            .title("Compression")
            .model(&gtk::StringList::new(&["Aucune", "Rapide", "Équilibrée", "Maximale"]))
            .build();
        level.set_selected(LEVELS.iter().position(|&l| l == compose.level).unwrap_or(2) as u32);
        let destination = adw::ActionRow::builder().title("Destination").activatable(true).use_markup(false).build();
        destination.add_suffix(&gtk::Image::from_icon_name("folder-open-symbolic"));
        let archive = adw::PreferencesGroup::builder().title("Archive").build();
        archive.add(&name);
        archive.add(&format);
        archive.add(&level);
        archive.add(&destination);

        let encrypts = adw::SwitchRow::builder().title("Protéger par mot de passe").build();
        let password = adw::PasswordEntryRow::builder().title("Mot de passe").build();
        let confirmation = adw::PasswordEntryRow::builder().title("Confirmer le mot de passe").build();
        let encryption = adw::PreferencesGroup::new();
        encryption.add(&encrypts);
        encryption.add(&password);
        encryption.add(&confirmation);

        let page = adw::PreferencesPage::new();
        page.add(&contents);
        page.add(&archive);
        page.add(&encryption);

        let create = gtk::Button::builder()
            .label("Compresser")
            .halign(gtk::Align::Center)
            .width_request(220)
            .css_classes(["pill", "suggested-action"])
            .build();
        let problem = hint("");
        let bottom = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_top(10)
            .margin_bottom(12)
            .build();
        bottom.append(&create);
        bottom.append(&problem);
        let root = adw::ToolbarView::builder().content(&page).bottom_bar_style(adw::ToolbarStyle::Raised).build();
        root.add_bottom_bar(&bottom);

        let this = Rc::new(Self {
            root,
            compose: RefCell::new(compose),
            sizes: RefCell::default(),
            contents,
            list,
            format,
            destination,
            encryption,
            password,
            confirmation,
            create,
            problem,
        });
        this.format.connect_selected_notify(glib::clone!(
            #[weak]
            this,
            move |row| this.change(|c| c.format = if row.selected() == 1 { ArchiveFormat::SevenZ } else { ArchiveFormat::Zip })
        ));
        level.connect_selected_notify(glib::clone!(
            #[weak]
            this,
            move |row| this.change(|c| c.level = LEVELS[(row.selected() as usize).min(3)])
        ));
        name.connect_changed(glib::clone!(
            #[weak]
            this,
            move |row| this.change(|c| c.name = row.text().into())
        ));
        encrypts.connect_active_notify(glib::clone!(
            #[weak]
            this,
            move |row| this.change(|c| c.encrypts = row.is_active())
        ));
        this.password.connect_changed(glib::clone!(
            #[weak]
            this,
            move |row| this.change(|c| c.password = row.text().into())
        ));
        this.confirmation.connect_changed(glib::clone!(
            #[weak]
            this,
            move |row| this.change(|c| c.confirmation = row.text().into())
        ));
        this.destination.connect_activated(glib::clone!(
            #[weak]
            this,
            #[weak]
            app,
            move |_| {
                glib::spawn_future_local(async move {
                    if let Some(folder) = app.pick_folder("Choisir la destination").await {
                        this.change(|c| c.folder = folder);
                    }
                });
            }
        ));
        this.create.connect_clicked(glib::clone!(
            #[weak]
            this,
            #[weak]
            app,
            move |_| {
                let compose = this.compose.borrow().clone();
                glib::spawn_future_local(app.create(compose, true));
            }
        ));
        this.show_inputs();
        this.show_state();
        this
    }

    pub fn add(self: &Rc<Self>, paths: &[PathBuf]) {
        self.compose.borrow_mut().add(paths);
        self.show_inputs();
        self.show_state();
    }

    fn change(&self, change: impl FnOnce(&mut Compose)) {
        change(&mut self.compose.borrow_mut());
        self.show_state();
    }

    fn show_state(&self) {
        let c = self.compose.borrow();
        self.format.set_subtitle(c.format_hint());
        self.destination.set_subtitle(&c.folder.to_string_lossy());
        self.encryption.set_description(c.encrypts.then(|| c.encryption_hint()));
        self.password.set_visible(c.encrypts);
        self.confirmation.set_visible(c.encrypts);
        let problem = c.problem();
        self.create.set_sensitive(problem.is_none());
        self.problem.set_text(problem.unwrap_or_default());
        self.problem.set_visible(problem.is_some());

        let count = text::count(c.inputs.len() as u64, "élément", "éléments");
        let sizes = self.sizes.borrow();
        let measured: Option<u64> = c.inputs.iter().map(|p| sizes.get(p).copied()).sum();
        self.contents.set_description(Some(&match measured {
            _ if c.inputs.is_empty() => "Aucun fichier".to_owned(),
            Some(total) => format!("{count}  ·  {}", text::size(total)),
            None => format!("{count}  ·  calcul de la taille…"),
        }));
    }

    fn show_inputs(self: &Rc<Self>) {
        self.list.remove_all();
        let inputs = self.compose.borrow().inputs.clone();
        for path in inputs.iter().take(SHOWN) {
            let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
            let row = adw::ActionRow::builder().title(&name).use_markup(false).title_lines(1).tooltip_text(path.to_string_lossy()).build();
            row.add_prefix(&gtk::Image::builder().gicon(&type_of(&name, path.is_dir()).0).pixel_size(24).build());
            if let Some(&size) = self.sizes.borrow().get(path) {
                row.add_suffix(&gtk::Label::builder().label(text::size(size)).css_classes(["dim-label", "numeric"]).build());
            }
            let remove = icon_button("window-close-symbolic", "Retirer de l’archive");
            let path = path.clone();
            remove.connect_clicked(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| {
                    this.compose.borrow_mut().inputs.retain(|p| *p != path);
                    this.show_inputs();
                    this.show_state();
                }
            ));
            row.add_suffix(&remove);
            self.list.append(&row);
        }
        if inputs.len() > SHOWN {
            let more = text::count((inputs.len() - SHOWN) as u64, "autre élément", "autres éléments");
            self.list.append(&adw::ActionRow::builder().title(format!("et {more}")).build());
        }
        let unknown: Vec<PathBuf> = inputs.into_iter().filter(|p| !self.sizes.borrow().contains_key(p)).collect();
        if !unknown.is_empty() {
            glib::spawn_future_local(glib::clone!(
                #[weak(rename_to = this)]
                self,
                async move {
                    let sizes = gio::spawn_blocking(move || {
                        unknown.into_iter().map(|p| (measure(&p), p)).map(|(s, p)| (p, s)).collect::<Vec<_>>()
                    });
                    if let Ok(sizes) = sizes.await {
                        this.sizes.borrow_mut().extend(sizes);
                        this.show_inputs();
                        this.show_state();
                    }
                }
            ));
        }
    }
}

/// Taille d'un fichier ou d'un dossier entier, sans suivre les liens.
fn measure(path: &Path) -> u64 {
    let Ok(meta) = path.symlink_metadata() else { return 0 };
    if !meta.is_dir() {
        return if meta.is_file() { meta.len() } else { 0 };
    }
    let mut total = 0;
    let mut folders = vec![path.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            match entry.metadata() {
                Ok(m) if m.is_dir() => folders.push(entry.path()),
                Ok(m) if m.is_file() => total += m.len(),
                _ => {}
            }
        }
    }
    total
}
