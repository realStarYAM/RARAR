//! Une archive ouverte : liste, recherche, aperçu et extraction.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use base64::Engine;
use gtk::{gdk, gio, glib};
use rarar_core::PreviewContent;

use super::{hint, label_of, labelled_button, type_of};
use crate::app::App;
use crate::drag::ArchiveContent;
use crate::engine;
use crate::text;
use crate::tree::{Archive, Item, Sort, parent_of};

/// Au-delà, l'aperçu attend qu'on le demande.
const AUTOMATIC_LIMIT: u64 = 64 << 20;
/// Assez pour juger d'un fichier ; au-delà, la mise en page du texte ralentirait la fenêtre.
const TEXT_LIMIT: usize = 60_000;

pub struct ArchiveView {
    pub root: adw::ToolbarView,
    pub archive: RefCell<Archive>,
    pub actions: gio::SimpleActionGroup,
    app: std::rc::Weak<App>,
    rows: gio::ListStore,
    selection: gtk::MultiSelection,
    list: gtk::ColumnView,
    menu: gtk::PopoverMenu,
    path: gtk::Box,
    search: gtk::SearchEntry,
    test: adw::ButtonContent,
    empty: gtk::Label,
    unlock: gtk::Button,
    split: adw::OverlaySplitView,
    preview: adw::Bin,
    details: gtk::Box,
    preview_request: Cell<u32>,
}

impl ArchiveView {
    pub fn new(app: &Rc<App>, archive: Archive) -> Rc<Self> {
        // ---- Barre d'actions
        let menu = gio::Menu::new();
        let all = gio::Menu::new();
        all.append(Some("Tout extraire ici"), Some("archive.extract-all"));
        all.append(Some("Tout extraire vers…"), Some("archive.extract-all-to"));
        let some = gio::Menu::new();
        some.append(Some("Extraire la sélection ici"), Some("archive.extract"));
        some.append(Some("Extraire la sélection vers…"), Some("archive.extract-to"));
        menu.append_section(None, &all);
        menu.append_section(None, &some);
        let extract = adw::SplitButton::builder()
            .child(&adw::ButtonContent::builder().icon_name("folder-download-symbolic").label("Extraire").build())
            .menu_model(&menu)
            .action_name("archive.extract-all")
            .css_classes(["suggested-action"])
            .build();
        extract.set_tooltip_text(Some("Tout extraire à côté de l’archive (Ctrl+E)"));
        extract.set_dropdown_tooltip("Autres extractions");
        let test_content = adw::ButtonContent::builder().icon_name("object-select-symbolic").label("Vérifier").build();
        let test = gtk::Button::builder().child(&test_content).css_classes(["flat"]).build();
        test.set_action_name(Some("archive.test"));
        test.set_tooltip_text(Some("Vérifier que l’archive n’est pas endommagée (Ctrl+T)"));
        test.update_property(&[gtk::accessible::Property::Label("Vérifier")]);
        let unlock = labelled_button("changes-prevent-symbolic", "Déverrouiller");
        unlock.add_css_class("flat");
        unlock.set_action_name(Some("archive.unlock"));
        let search = gtk::SearchEntry::builder().hexpand(true).halign(gtk::Align::End).width_chars(8).max_width_chars(24).build();
        let show_preview = gtk::ToggleButton::builder().icon_name("sidebar-show-right-symbolic").css_classes(["flat"]).build();
        label_of(&show_preview, "Aperçu");
        let bar = gtk::Box::builder().spacing(6).css_classes(["barre"]).build();
        bar.append(&extract);
        bar.append(&test);
        bar.append(&unlock);
        bar.append(&search);
        bar.append(&show_preview);

        // ---- Liste
        let rows = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::MultiSelection::new(Some(rows.clone()));
        let list = gtk::ColumnView::builder().model(&selection).css_classes(["data-table"]).build();
        list.update_property(&[gtk::accessible::Property::Label("Contenu de l’archive")]);
        let scroller = gtk::ScrolledWindow::builder().child(&list).vexpand(true).build();
        let empty = gtk::Label::builder().css_classes(["dim-label"]).can_target(false).valign(gtk::Align::Center).build();
        let overlay = gtk::Overlay::builder().child(&scroller).build();
        overlay.add_overlay(&empty);
        let path = gtk::Box::builder().css_classes(["chemin"]).margin_start(8).margin_end(8).margin_bottom(4).build();
        let path_scroller =
            gtk::ScrolledWindow::builder().vscrollbar_policy(gtk::PolicyType::Never).child(&path).propagate_natural_height(true).build();
        let left = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
        left.append(&path_scroller);
        left.append(&overlay);

        let item_menu = gio::Menu::new();
        for (label, action) in [
            ("Ouvrir", "archive.open"),
            ("Extraire ici", "archive.extract"),
            ("Extraire vers…", "archive.extract-to"),
            ("Copier le chemin", "archive.copy"),
        ] {
            item_menu.append(Some(label), Some(action));
        }
        let menu = gtk::PopoverMenu::builder().menu_model(&item_menu).has_arrow(false).halign(gtk::Align::Start).build();
        menu.set_parent(&overlay);

        // ---- Aperçu
        let preview = adw::Bin::builder().vexpand(true).build();
        let details = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
        let side = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(16)
            .margin_top(16)
            .margin_bottom(16)
            .margin_start(16)
            .margin_end(16)
            .build();
        side.append(&preview);
        side.append(&details);
        let split = adw::OverlaySplitView::builder()
            .content(&left)
            .sidebar(&side)
            .sidebar_position(gtk::PackType::End)
            .sidebar_width_fraction(0.32)
            .min_sidebar_width(260.0)
            .max_sidebar_width(460.0)
            .show_sidebar(app.prefs.borrow().show_preview)
            .build();
        split.bind_property("show-sidebar", &show_preview, "active").sync_create().bidirectional().build();
        let root = adw::ToolbarView::builder().content(&split).build();
        root.add_top_bar(&bar);

        let this = Rc::new(Self {
            root,
            archive: RefCell::new(archive),
            actions: gio::SimpleActionGroup::new(),
            app: Rc::downgrade(app),
            rows,
            selection,
            list,
            menu,
            path,
            search,
            test: test_content,
            empty,
            unlock,
            split,
            preview,
            details,
            preview_request: Cell::new(0),
        });
        this.add_columns();
        this.add_actions();
        this.root.connect_destroy(glib::clone!(
            #[strong(rename_to = menu)]
            this.menu,
            move |_| menu.unparent()
        ));
        this.selection.connect_selection_changed(glib::clone!(
            #[weak]
            this,
            move |_, _, _| this.show_selection()
        ));
        this.list.connect_activate(glib::clone!(
            #[weak]
            this,
            move |_, position| {
                if let Some(item) = this.item(position) {
                    this.open(item);
                }
            }
        ));
        this.search.connect_search_changed(glib::clone!(
            #[weak]
            this,
            move |entry| {
                let text = entry.text().to_string();
                if this.archive.borrow().search != text {
                    this.archive.borrow_mut().search = text;
                    this.show_rows();
                }
            }
        ));
        this.search.connect_stop_search(glib::clone!(
            #[weak]
            this,
            move |entry| {
                entry.set_text("");
                this.list.grab_focus();
            }
        ));
        this.split.connect_show_sidebar_notify(glib::clone!(
            #[weak]
            this,
            move |split| {
                // Dans une fenêtre étroite, le volet se cache seul : ce n'est pas un choix.
                if let Some(app) = this.app.upgrade().filter(|_| !split.is_collapsed()) {
                    app.prefs.borrow_mut().show_preview = split.shows_sidebar();
                    app.prefs.borrow().save();
                }
                this.show_selection();
            }
        ));
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak]
            this,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, state| {
                let menu_key = key == gdk::Key::Menu || (key == gdk::Key::F10 && state.contains(gdk::ModifierType::SHIFT_MASK));
                match key {
                    gdk::Key::BackSpace => {
                        this.go_up();
                    }
                    _ if menu_key && !this.selected().is_empty() => this.show_menu(24.0, 48.0),
                    _ => return glib::Propagation::Proceed,
                }
                glib::Propagation::Stop
            }
        ));
        this.list.add_controller(keys);
        this.enter("");
        this
    }

    /// Une fenêtre étroite garde la liste lisible.
    pub fn set_narrow(&self, narrow: bool) {
        self.split.set_collapsed(narrow);
        self.test.set_label(if narrow { "" } else { "Vérifier" });
        // Le nom et la taille d'abord ; le reste est dans l'aperçu.
        for column in self.list.columns().iter::<gtk::ColumnViewColumn>().flatten().skip(2) {
            column.set_visible(!narrow);
        }
        let wanted = self.app.upgrade().is_some_and(|a| a.prefs.borrow().show_preview);
        self.split.set_show_sidebar(!narrow && wanted);
    }

    pub fn focus(&self) {
        self.list.grab_focus();
    }

    // ---- Colonnes

    fn add_columns(self: &Rc<Self>) {
        for (title, sort, width) in
            [("Nom", Sort::Name, 0), ("Taille", Sort::Size, 95), ("Compressé", Sort::Packed, 105), ("Modifié", Sort::Modified, 150)]
        {
            let factory = gtk::SignalListItemFactory::new();
            factory.connect_setup(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, cell| {
                    let Some(cell) = cell.downcast_ref::<gtk::ColumnViewCell>() else { return };
                    let widget = if sort == Sort::Name { name_cell() } else { value_cell() };
                    this.add_gestures(&widget, cell);
                    cell.set_child(Some(&widget));
                }
            ));
            factory.connect_bind(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, cell| {
                    let Some(cell) = cell.downcast_ref::<gtk::ColumnViewCell>() else { return };
                    let (Some(object), Some(child)) = (cell.item().and_downcast::<glib::BoxedAnyObject>(), cell.child()) else { return };
                    let item = object.borrow::<Item>();
                    match child.downcast::<gtk::Box>() {
                        Ok(child) if sort == Sort::Name => bind_name(&child, &item, this.archive.borrow().is_searching()),
                        Ok(child) => {
                            let value = match sort {
                                Sort::Size => item.size.map(text::size),
                                Sort::Packed => item.packed.map(text::size),
                                _ => item.date("%d/%m/%Y %H:%M"),
                            };
                            if let Some(label) = child.first_child().and_downcast::<gtk::Label>() {
                                label.set_text(value.as_deref().unwrap_or("—"));
                            }
                        }
                        Err(_) => {}
                    }
                }
            ));
            let column = gtk::ColumnViewColumn::builder().title(title).factory(&factory).resizable(true).build();
            if width > 0 {
                column.set_fixed_width(width);
            } else {
                column.set_expand(true);
            }
            // Le tri se fait dans `Archive::rows` ; ce trieur ne sert qu'à rendre l'en-tête cliquable.
            column.set_sorter(Some(&gtk::CustomSorter::new(|_, _| gtk::Ordering::Equal)));
            self.list.append_column(&column);
        }
        if let Some(sorter) = self.list.sorter().and_downcast::<gtk::ColumnViewSorter>() {
            sorter.connect_changed(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |sorter, _| {
                    let title = sorter.primary_sort_column().and_then(|c| c.title());
                    let sort = match title.as_deref() {
                        Some("Taille") => Sort::Size,
                        Some("Compressé") => Sort::Packed,
                        Some("Modifié") => Sort::Modified,
                        _ => Sort::Name,
                    };
                    let mut archive = this.archive.borrow_mut();
                    (archive.sort, archive.descending) = (sort, sorter.primary_sort_order() == gtk::SortType::Descending);
                    drop(archive);
                    this.show_rows();
                }
            ));
        }
    }

    /// Clic droit et glisser, sur chaque cellule.
    fn add_gestures(self: &Rc<Self>, widget: &gtk::Box, cell: &gtk::ColumnViewCell) {
        let click = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            cell,
            #[weak]
            widget,
            move |gesture, _, x, y| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                this.select_for_action(cell.position());
                let point = gtk::graphene::Point::new(x as f32, y as f32);
                if let Some(p) = this.menu.parent().and_then(|parent| widget.compute_point(&parent, &point)) {
                    this.show_menu(p.x().into(), p.y().into());
                }
            }
        ));
        widget.add_controller(click);

        let drag = gtk::DragSource::builder().actions(gdk::DragAction::COPY).build();
        drag.connect_prepare(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            cell,
            #[upgrade_or]
            None,
            move |source, _, _| {
                this.select_for_action(cell.position());
                let items = this.selected();
                let archive = this.archive.borrow();
                if items.is_empty() || (archive.password.is_none() && items.iter().any(|i| i.encrypted || (i.is_folder && archive.is_locked()))) {
                    return None;
                }
                let icon = type_of(items[0].name(), items[0].is_folder).0;
                let theme = gtk::IconTheme::for_display(&this.list.display());
                let picture =
                    theme.lookup_by_gicon(&icon, 48, this.list.scale_factor(), gtk::TextDirection::None, gtk::IconLookupFlags::empty());
                source.set_icon(Some(&picture), 0, 0);
                Some(ArchiveContent::new(items, archive.path.clone(), archive.password.clone()).upcast())
            }
        ));
        widget.add_controller(drag);
    }

    /// Agir hors de la sélection la remplace, comme dans un gestionnaire de fichiers.
    fn select_for_action(&self, position: u32) {
        if position != gtk::INVALID_LIST_POSITION && !self.selection.is_selected(position) {
            self.selection.select_item(position, true);
        }
    }

    fn show_menu(&self, x: f64, y: f64) {
        self.menu.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        self.menu.popup();
    }

    // ---- Navigation

    fn item(&self, position: u32) -> Option<Item> {
        let object = self.rows.item(position).and_downcast::<glib::BoxedAnyObject>()?;
        let item = object.borrow::<Item>().clone();
        Some(item)
    }

    pub fn selected(&self) -> Vec<Item> {
        let set = self.selection.selection();
        (0..set.size()).filter_map(|i| self.item(set.nth(i as u32))).collect()
    }

    fn enter(self: &Rc<Self>, folder: &str) {
        let mut archive = self.archive.borrow_mut();
        archive.folder = folder.to_owned();
        archive.search.clear();
        let parts = archive.path_parts();
        drop(archive);
        self.search.set_text("");
        let prompt = match parts.len() {
            1 => "Rechercher".to_owned(),
            n => format!("Rechercher dans {}", parts[n - 1].0),
        };
        self.search.set_placeholder_text(Some(&prompt));
        self.search.update_property(&[gtk::accessible::Property::Label(&prompt)]);

        while let Some(child) = self.path.first_child() {
            self.path.remove(&child);
        }
        for (i, (name, path)) in parts.into_iter().enumerate() {
            if i > 0 {
                self.path.append(&gtk::Label::builder().label("›").css_classes(["dim-label"]).build());
            }
            let label = gtk::Label::builder().label(&name).ellipsize(gtk::pango::EllipsizeMode::Middle).max_width_chars(28).build();
            let button = gtk::Button::builder().child(&label).css_classes(["flat"]).build();
            button.connect_clicked(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.enter(&path)
            ));
            self.path.append(&button);
        }
        self.show_rows();
    }

    /// Remonte d'un niveau, en gardant sélectionné le dossier que l'on quitte.
    pub fn go_up(self: &Rc<Self>) -> bool {
        let left = self.archive.borrow().folder.clone();
        if left.is_empty() {
            return false;
        }
        self.enter(parent_of(&left));
        let position = (0..self.rows.n_items()).find(|&i| self.item(i).is_some_and(|item| item.id == left));
        if let Some(position) = position {
            self.list.scroll_to(position, None, gtk::ListScrollFlags::SELECT | gtk::ListScrollFlags::FOCUS, None);
        }
        true
    }

    fn open(self: &Rc<Self>, item: Item) {
        if item.is_folder {
            self.enter(&item.id);
            if self.rows.n_items() > 0 {
                self.list.scroll_to(0, None, gtk::ListScrollFlags::FOCUS, None);
            }
        } else if let Some(app) = self.app.upgrade() {
            glib::spawn_future_local(app.open_item(self.clone(), item));
        }
    }

    fn show_rows(self: &Rc<Self>) {
        let archive = self.archive.borrow();
        let rows: Vec<_> = archive.rows().into_iter().map(glib::BoxedAnyObject::new).collect();
        self.empty.set_text(&match () {
            () if !rows.is_empty() => String::new(),
            () if archive.is_searching() => format!("Aucun résultat pour « {} »", archive.search.trim()),
            () => "Dossier vide".into(),
        });
        drop(archive);
        self.rows.splice(0, self.rows.n_items(), &rows);
        self.show_selection();
    }

    pub fn set_password(self: &Rc<Self>, password: String) {
        self.archive.borrow_mut().password = Some(password);
        self.show_selection();
    }

    // ---- Actions

    fn add_actions(self: &Rc<Self>) {
        type Run = fn(&Rc<ArchiveView>, Rc<App>);
        let actions: [(&str, Run); 10] = [
            ("extract-all", |v, app| drop(glib::spawn_future_local(app.extract_from(v.clone(), Vec::new(), false)))),
            ("extract-all-to", |v, app| drop(glib::spawn_future_local(app.extract_from(v.clone(), Vec::new(), true)))),
            ("extract", |v, app| drop(glib::spawn_future_local(app.extract_from(v.clone(), v.selected_ids(), false)))),
            ("extract-to", |v, app| drop(glib::spawn_future_local(app.extract_from(v.clone(), v.selected_ids(), true)))),
            ("test", |v, app| drop(glib::spawn_future_local(app.test_view(v.clone())))),
            ("unlock", |v, app| {
                let view = v.clone();
                glib::spawn_future_local(async move { app.unlock(view).await });
            }),
            ("open", |v, _| {
                if let [item] = v.selected().as_slice() {
                    v.open(item.clone());
                }
            }),
            ("copy", |v, _| v.list.clipboard().set_text(&v.selected_ids().join("\n"))),
            ("search", |v, _| {
                v.search.grab_focus();
            }),
            ("up", |v, _| {
                v.go_up();
            }),
        ];
        for (name, run) in actions {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, _| {
                    if let Some(app) = this.app.upgrade() {
                        run(&this, app);
                    }
                }
            ));
            self.actions.add_action(&action);
        }
    }

    fn selected_ids(&self) -> Vec<String> {
        self.selected().into_iter().map(|i| i.id).collect()
    }

    fn enable(&self, action: &str, enabled: bool) {
        if let Some(action) = self.actions.lookup_action(action).and_downcast::<gio::SimpleAction>() {
            action.set_enabled(enabled);
        }
    }

    // ---- Aperçu

    fn show_selection(self: &Rc<Self>) {
        let count = self.selection.selection().size();
        for action in ["extract", "extract-to", "copy"] {
            self.enable(action, count > 0);
        }
        self.enable("open", count == 1);
        self.unlock.set_visible(self.archive.borrow().is_locked());
        self.preview_request.set(self.preview_request.get().wrapping_add(1));
        if !self.split.shows_sidebar() {
            return;
        }
        while let Some(child) = self.details.first_child() {
            self.details.remove(&child);
        }
        let single = if count == 1 { self.selected().pop() } else { None };
        let Some(item) = single else {
            self.preview.set_child(Some(&match count {
                0 => message("Aucune sélection", "Choisir un fichier pour le voir ici."),
                n => message(&format!("{n} éléments sélectionnés"), "Les faire glisser vers un dossier pour les extraire."),
            }));
            return;
        };
        self.show_details(&item);
        let archive = self.archive.borrow();
        // Dans une archive solide, il faut décoder tout ce qui précède.
        let size = item.size.unwrap_or(archive.listing.archive_size);
        let cost = if archive.listing.solid { size.max(archive.listing.archive_size) } else { size };
        let locked = item.encrypted && archive.password.is_none();
        drop(archive);
        if item.is_folder || item.is_link {
            self.preview.set_child(Some(&placeholder(&item, None)));
        } else if locked {
            let button = gtk::Button::builder().label("Déverrouiller").css_classes(["habille"]).action_name("archive.unlock").build();
            self.preview.set_child(Some(&placeholder(&item, Some(button.upcast()))));
        } else if cost > AUTOMATIC_LIMIT {
            let button = gtk::Button::with_label("Charger l’aperçu");
            let shown = item.clone();
            button.connect_clicked(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.load_preview(shown.clone())
            ));
            self.preview.set_child(Some(&placeholder(&item, Some(button.upcast()))));
        } else {
            self.load_preview(item);
        }
    }

    fn load_preview(self: &Rc<Self>, item: Item) {
        let request = self.preview_request.get().wrapping_add(1);
        self.preview_request.set(request);
        let (path, password) = {
            let archive = self.archive.borrow();
            (archive.path.clone(), archive.password.clone())
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = this)]
            self,
            async move {
                // Laisse passer une rafale de flèches au clavier avant de travailler.
                glib::timeout_future(Duration::from_millis(120)).await;
                if this.preview_request.get() != request {
                    return;
                }
                let wait = gtk::Spinner::builder().spinning(true).width_request(32).height_request(32).halign(gtk::Align::Center).build();
                this.preview.set_child(Some(&wait));
                let content = engine::preview(path, item.id.clone(), password).await;
                let open = || Some(gtk::Button::builder().label("Ouvrir").css_classes(["habille"]).action_name("archive.open").build().upcast());
                let widget = match content {
                    Ok(PreviewContent::Text { text, truncated, .. }) => text_view(&text, truncated),
                    Ok(PreviewContent::Image { base64_data, .. }) => match picture(base64_data).await {
                        Some(picture) => picture,
                        None => placeholder(&item, open()),
                    },
                    Ok(PreviewContent::Binary { .. }) => placeholder(&item, open()),
                    Err(e) => placeholder(&item, Some(hint(&e.description()).upcast())),
                };
                if this.preview_request.get() == request {
                    this.preview.set_child(Some(&widget));
                }
            }
        ));
    }

    fn show_details(&self, item: &Item) {
        let name = gtk::Label::builder()
            .label(item.name())
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .lines(3)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["heading"])
            .build();
        self.details.append(&name);
        let grid = gtk::Grid::builder().column_spacing(12).row_spacing(4).build();
        let kind = if item.is_link { "Lien".into() } else { type_of(item.name(), item.is_folder).1 };
        let inside = self.archive.borrow().tree.contents(&item.id).len() as u64;
        let lines = [
            ("Type", Some(kind)),
            ("Contenu", item.is_folder.then(|| text::count(inside, "élément", "éléments"))),
            ("Taille", item.size.map(text::size)),
            ("Compressé", item.packed.map(text::size)),
            ("Modifié", item.date("%d/%m/%Y à %H:%M")),
        ];
        for (i, (label, value)) in lines.into_iter().filter_map(|(l, v)| Some((l, v?))).enumerate() {
            let label = hint(label);
            label.set_xalign(0.0);
            label.set_valign(gtk::Align::Start);
            grid.attach(&label, 0, i as i32, 1, 1);
            let value = gtk::Label::builder().label(&value).xalign(0.0).wrap(true).css_classes(["caption"]).build();
            grid.attach(&value, 1, i as i32, 1, 1);
        }
        self.details.append(&grid);
    }
}

fn name_cell() -> gtk::Box {
    let cell = gtk::Box::builder().spacing(10).build();
    cell.append(&gtk::Image::builder().pixel_size(20).build());
    let lock = gtk::Image::builder().icon_name("changes-prevent-symbolic").pixel_size(12).css_classes(["dim-label"]).build();
    label_of(&lock, "Chiffré");
    cell.append(&lock);
    let lines = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).hexpand(true).build();
    lines.append(&gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).build());
    let place = hint("");
    place.set_xalign(0.0);
    place.set_wrap(false);
    place.set_ellipsize(gtk::pango::EllipsizeMode::Start);
    lines.append(&place);
    cell.append(&lines);
    cell
}

fn bind_name(cell: &gtk::Box, item: &Item, searching: bool) {
    let icon = cell.first_child().and_downcast::<gtk::Image>();
    let lock = icon.as_ref().and_then(|i| i.next_sibling());
    let lines = lock.as_ref().and_then(|l| l.next_sibling());
    let name = lines.and_then(|l| l.first_child()).and_downcast::<gtk::Label>();
    let place = name.as_ref().and_then(|n| n.next_sibling()).and_downcast::<gtk::Label>();
    let (Some(icon), Some(lock), Some(name), Some(place)) = (icon, lock, name, place) else { return };
    icon.set_from_gicon(&type_of(item.name(), item.is_folder).0);
    lock.set_visible(item.encrypted);
    name.set_text(item.name());
    place.set_text(item.parent());
    place.set_visible(searching && !item.parent().is_empty());
}

fn value_cell() -> gtk::Box {
    let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    cell.append(&gtk::Label::builder().xalign(0.0).hexpand(true).css_classes(["dim-label", "numeric"]).build());
    cell
}

fn column() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build()
}

fn message(title: &str, text: &str) -> gtk::Widget {
    let column = column();
    column.append(&gtk::Label::builder().label(title).css_classes(["heading"]).build());
    let text = hint(text);
    text.set_justify(gtk::Justification::Center);
    column.append(&text);
    column.upcast()
}

fn placeholder(item: &Item, extra: Option<gtk::Widget>) -> gtk::Widget {
    let column = column();
    column.append(&gtk::Image::builder().gicon(&type_of(item.name(), item.is_folder).0).pixel_size(64).build());
    if let Some(extra) = extra {
        extra.set_halign(gtk::Align::Center);
        column.append(&extra);
    }
    column.upcast()
}

fn text_view(text: &str, truncated: bool) -> gtk::Widget {
    let end = text.char_indices().nth(TEXT_LIMIT).map(|(i, _)| i);
    // GTK refuse un texte qui contient un caractère nul.
    let mut shown = text[..end.unwrap_or(text.len())].replace('\0', "\u{fffd}");
    if truncated || end.is_some() {
        shown.push_str("\n…");
    }
    let view = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::WordChar)
        .css_classes(["apercu-texte"])
        .build();
    view.update_property(&[gtk::accessible::Property::Label("Aperçu du texte")]);
    view.buffer().set_text(&shown);
    gtk::ScrolledWindow::builder().child(&view).build().upcast()
}

/// Décode l'image hors du fil de l'interface. `None` si elle est abîmée, ou d'un format inconnu ici.
async fn picture(data: String) -> Option<gtk::Widget> {
    let decode = move || {
        let bytes = base64::engine::general_purpose::STANDARD.decode(data).ok()?;
        gdk::Texture::from_bytes(&glib::Bytes::from_owned(bytes)).ok()
    };
    let texture = gio::spawn_blocking(decode).await.ok()??;
    let picture = gtk::Picture::builder().paintable(&texture).content_fit(gtk::ContentFit::ScaleDown).build();
    picture.update_property(&[gtk::accessible::Property::Label("Aperçu de l’image")]);
    Some(picture.upcast())
}
