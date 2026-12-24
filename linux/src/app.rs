//! La fenêtre et tout ce qu'elle fait : ouvrir, compresser, extraire, questionner.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use rarar_core::{ArchiveFormat, ConflictPolicy, ExtractOptions, ExtractTarget};

use crate::compose::Compose;
use crate::engine::{self, Failure, Request as Work};
use crate::extracted;
use crate::operation::{Kind, Operation};
use crate::prefs::{Prefs, Theme};
use crate::theme;
use crate::request::{Action, Request, is_archive};
use crate::tree::{Archive, Item, Tree};
use crate::views::archive::ArchiveView;
use crate::views::compose::ComposeView;
use crate::views::home::HomeView;
use crate::views::{hint, icon_button, settings};

#[derive(Clone)]
enum Screen {
    Home(Rc<HomeView>),
    Opening(adw::StatusPage, String),
    Archive(Rc<ArchiveView>),
    Compose(Rc<ComposeView>),
}

pub struct App {
    pub window: adw::ApplicationWindow,
    pub prefs: RefCell<Prefs>,
    screen: RefCell<Screen>,
    /// Change à chaque écran : une ouverture lente sait ainsi qu'elle n'est plus attendue.
    turn: Cell<u32>,
    host: adw::Bin,
    title: adw::WindowTitle,
    back: gtk::Button,
    tray: gtk::Box,
    tray_scroller: gtk::ScrolledWindow,
    operations: RefCell<Vec<Rc<Operation>>>,
    asking: Cell<bool>,
    narrow: Cell<bool>,
    leaving: Cell<bool>,
    inhibited: Cell<u32>,
}

impl App {
    pub fn new(application: &adw::Application) -> Rc<Self> {
        let host = adw::Bin::builder().vexpand(true).css_classes(["corps"]).build();
        let title = adw::WindowTitle::new("RARAR", "");
        let back = icon_button("go-previous-symbolic", "Retour");
        back.set_action_name(Some("win.back"));
        let menu = gio::Menu::new();
        let files = gio::Menu::new();
        files.append(Some("Ouvrir une archive…"), Some("win.open"));
        files.append(Some("Compresser des fichiers…"), Some("win.compress"));
        files.append(Some("Compresser un dossier…"), Some("win.compress-folder"));
        let other = gio::Menu::new();
        other.append(Some("Réglages"), Some("win.settings"));
        other.append(Some("Licences et crédits"), Some("win.licenses"));
        other.append(Some("À propos de RARAR"), Some("win.about"));
        menu.append_section(None, &files);
        menu.append_section(None, &other);
        let more = gtk::MenuButton::builder().icon_name("open-menu-symbolic").primary(true).menu_model(&menu).build();
        crate::views::label_of(&more, "Menu principal");
        let bar = adw::HeaderBar::builder().title_widget(&title).build();
        bar.pack_start(&back);
        bar.pack_end(&more);

        let tray = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .build();
        let tray_scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(260)
            .child(&adw::Clamp::builder().maximum_size(640).child(&tray).build())
            .visible(false)
            .build();
        let content = adw::ToolbarView::builder().content(&host).build();
        content.add_top_bar(&bar);
        content.add_bottom_bar(&tray_scroller);
        let window = adw::ApplicationWindow::builder()
            .application(application)
            .title("RARAR")
            .default_width(1060)
            .default_height(700)
            .width_request(360)
            .height_request(420)
            .content(&content)
            .build();
        let this = Rc::new_cyclic(|_| Self {
            window,
            prefs: RefCell::new(Prefs::load()),
            screen: RefCell::new(Screen::Opening(adw::StatusPage::new(), String::new())),
            turn: Cell::new(0),
            host,
            title,
            back,
            tray,
            tray_scroller,
            operations: RefCell::default(),
            asking: Cell::new(false),
            narrow: Cell::new(false),
            leaving: Cell::new(false),
            inhibited: Cell::new(0),
        });
        this.apply_theme();
        adw::StyleManager::default().connect_high_contrast_notify(glib::clone!(
            #[weak]
            this,
            move |_| this.apply_theme()
        ));
        this.add_actions();
        this.accept_drops();
        this.watch_width();
        this.window.connect_close_request(glib::clone!(
            #[weak]
            this,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                if this.leaving.get() || !this.is_working() {
                    return glib::Propagation::Proceed;
                }
                glib::spawn_future_local(this.clone().leave());
                glib::Propagation::Stop
            }
        ));
        this.go_home();
        this
    }

    // ---- Apparence

    pub fn apply_theme(&self) {
        let prefs = self.prefs.borrow();
        let otherwise = match prefs.theme {
            Theme::System => adw::ColorScheme::Default,
            Theme::Light => adw::ColorScheme::ForceLight,
            Theme::Dark => adw::ColorScheme::ForceDark,
        };
        theme::apply(prefs.style.as_deref().and_then(rarar_core::themes::theme), prefs.effects, otherwise);
    }

    pub fn change_prefs(&self, change: impl FnOnce(&mut Prefs)) {
        let mut prefs = self.prefs.borrow_mut();
        change(&mut prefs);
        prefs.save();
    }

    fn watch_width(self: &Rc<Self>) {
        let condition = adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MaxWidth, 760.0, adw::LengthUnit::Sp);
        let breakpoint = adw::Breakpoint::new(condition);
        for (signal, narrow) in [("apply", true), ("unapply", false)] {
            breakpoint.connect_local(
                signal,
                false,
                glib::clone!(
                    #[weak(rename_to = this)]
                    self,
                    #[upgrade_or]
                    None,
                    move |_| {
                        this.narrow.set(narrow);
                        if let Some(view) = this.archive_view() {
                            view.set_narrow(narrow);
                        }
                        None
                    }
                ),
            );
        }
        self.window.add_breakpoint(breakpoint);
    }

    // ---- Écrans

    fn show(self: &Rc<Self>, screen: Screen) {
        self.turn.set(self.turn.get().wrapping_add(1));
        let (root, title, subtitle): (gtk::Widget, String, String) = match &screen {
            Screen::Home(v) => (v.root.clone().upcast(), "RARAR".into(), String::new()),
            Screen::Opening(page, name) => (page.clone().upcast(), name.clone(), String::new()),
            Screen::Archive(v) => {
                let archive = v.archive.borrow();
                (v.root.clone().upcast(), archive.name(), archive.summary())
            }
            Screen::Compose(v) => (v.root.clone().upcast(), "Nouvelle archive".into(), String::new()),
        };
        let at_home = matches!(screen, Screen::Home(_));
        let view = match &screen {
            Screen::Archive(v) => Some(v.clone()),
            _ => None,
        };
        self.window.insert_action_group("archive", view.as_ref().map(|v| &v.actions));
        self.screen.replace(screen);
        self.host.set_child(Some(&root));
        self.title.set_title(&title);
        self.title.set_subtitle(&subtitle);
        self.window.set_title(Some(&if at_home { title } else { format!("{title} — RARAR") }));
        self.back.set_visible(!at_home);
        if let Some(view) = view {
            view.set_narrow(self.narrow.get());
            view.focus();
        }
    }

    pub fn go_home(self: &Rc<Self>) {
        let home = HomeView::new(self);
        self.show(Screen::Home(home));
    }

    fn go_back(self: &Rc<Self>) {
        if self.archive_view().is_some_and(|v| v.go_up()) {
            return;
        }
        if !matches!(&*self.screen.borrow(), Screen::Home(_)) {
            glib::idle_add_local_once(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move || this.go_home()
            ));
        }
    }

    fn archive_view(&self) -> Option<Rc<ArchiveView>> {
        match &*self.screen.borrow() {
            Screen::Archive(v) => Some(v.clone()),
            _ => None,
        }
    }

    fn compose_view(&self) -> Option<Rc<ComposeView>> {
        match &*self.screen.borrow() {
            Screen::Compose(v) => Some(v.clone()),
            _ => None,
        }
    }

    fn add_actions(self: &Rc<Self>) {
        type Run = fn(Rc<App>);
        let actions: [(&str, Run); 7] = [
            ("open", |app| {
                glib::spawn_future_local(async move {
                    if let Some(path) = app.pick_archive().await {
                        app.open(path).await;
                    }
                });
            }),
            ("compress", |app| {
                glib::spawn_future_local(async move {
                    let files = app.pick_files().await;
                    app.add_or_compose(&files);
                });
            }),
            ("compress-folder", |app| {
                glib::spawn_future_local(async move {
                    if let Some(folder) = app.pick_folder("Choisir un dossier à compresser").await {
                        app.add_or_compose(&[folder]);
                    }
                });
            }),
            ("settings", |app| settings::show(&app)),
            ("licenses", |app| settings::show_licenses(&app)),
            ("about", |app| settings::show_about(&app)),
            ("back", |app| app.go_back()),
        ];
        for (name, run) in actions {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, _| run(this)
            ));
            self.window.add_action(&action);
        }
    }

    // ---- Recevoir

    pub fn handle(self: &Rc<Self>, request: Request) {
        let (app, paths) = (self.clone(), request.paths);
        if paths.is_empty() {
            return;
        }
        glib::spawn_future_local(async move {
            match request.action {
                Action::Open if paths.len() == 1 => app.open(paths[0].clone()).await,
                Action::Open | Action::Receive => app.receive(paths, true),
                Action::Extract => app.extract_each(paths, None),
                Action::ExtractTo => {
                    if let Some(folder) = app.pick_folder("Extraire vers").await {
                        app.extract_each(paths, Some(folder));
                    }
                }
                Action::Test => {
                    for path in paths {
                        glib::spawn_future_local(app.clone().test(path, None));
                    }
                }
                Action::Zip | Action::SevenZ => {
                    let format = if request.action == Action::Zip { ArchiveFormat::Zip } else { ArchiveFormat::SevenZ };
                    let level = app.prefs.borrow().level;
                    app.create(Compose::new(&paths, format, level), false).await;
                }
                Action::Compress => app.compose(&paths),
            }
        });
    }

    /// Point d'entrée commun au glisser-déposer et au gestionnaire de fichiers.
    fn receive(self: &Rc<Self>, paths: Vec<PathBuf>, from_files: bool) {
        if let Some(view) = self.compose_view() {
            view.add(&paths);
        } else if !paths.iter().all(|p| is_archive(p)) {
            self.compose(&paths);
        } else if paths.len() > 1 || (from_files && self.prefs.borrow().extract_on_open) {
            self.extract_each(paths, None);
        } else if let Some(path) = paths.into_iter().next() {
            glib::spawn_future_local(self.clone().open(path));
        }
    }

    fn accept_drops(self: &Rc<Self>) {
        let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        // Pas ce qui vient de notre propre liste.
        target.connect_accept(|_, drop| drop.drag().is_none() && drop.formats().contains_type(gdk::FileList::static_type()));
        let show = |targeted: bool| {
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move || {
                    if let Screen::Home(home) = &*this.screen.borrow() {
                        home.set_targeted(targeted);
                    }
                }
            )
        };
        let (enter, leave, dropped) = (show(true), show(false), show(false));
        target.connect_enter(move |_, _, _| {
            enter();
            gdk::DragAction::COPY
        });
        target.connect_leave(move |_| leave());
        target.connect_drop(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[upgrade_or]
            false,
            move |_, value, _, _| {
                dropped();
                let Ok(files) = value.get::<gdk::FileList>() else { return false };
                let paths: Vec<PathBuf> = files.files().iter().filter_map(|f| f.path()).collect();
                this.window.present();
                if paths.is_empty() {
                    glib::spawn_future_local(this.clone().show_error(
                        "Ces éléments n’ont pas pu être lus".into(),
                        "Les enregistrer d’abord dans un dossier, puis les déposer dans RARAR.".into(),
                    ));
                } else {
                    // Laisse le glisser se terminer avant de changer d'écran.
                    let app = this.clone();
                    glib::idle_add_local_once(move || app.receive(paths, false));
                }
                true
            }
        ));
        self.window.add_controller(target);
    }

    // ---- Ouvrir et préparer

    pub async fn open(self: Rc<Self>, path: PathBuf) {
        let name = name_of(&path);
        let previous = match &*self.screen.borrow() {
            Screen::Opening(..) => None,
            screen => Some(screen.clone()),
        };
        let page = adw::StatusPage::builder().title("Ouverture…").description(glib::markup_escape_text(&name)).build();
        page.set_child(Some(&gtk::Spinner::builder().spinning(true).width_request(48).height_request(48).halign(gtk::Align::Center).build()));
        self.show(Screen::Opening(page, name.clone()));
        let turn = self.turn.get();
        let mut password = None;
        let failure = loop {
            let result = engine::list(path.clone(), password.clone()).await;
            if self.turn.get() != turn {
                return;
            }
            match result {
                Ok(listing) => {
                    let built = gio::spawn_blocking(move || (Tree::new(&listing.entries), listing)).await;
                    if self.turn.get() != turn {
                        return;
                    }
                    let Ok((tree, mut listing)) = built else { break Some(Failure::internal()) };
                    listing.entries = Vec::new();
                    self.prefs.borrow_mut().add_recent(&path);
                    let view = ArchiveView::new(&self, Archive::new(path, listing, tree, password));
                    self.show(Screen::Archive(view));
                    return;
                }
                Err(e) if e.needs_password() => {
                    let answer = self.ask_password(&name, password.is_some()).await;
                    if self.turn.get() != turn {
                        return;
                    }
                    match answer {
                        Some(answer) => password = Some(answer),
                        None => break None,
                    }
                }
                Err(e) => break Some(e),
            }
        };
        match previous {
            Some(screen) => self.show(screen),
            None => self.go_home(),
        }
        if let Some(failure) = failure {
            self.show_error(format!("Impossible d’ouvrir « {name} »"), failure.description()).await;
        }
    }

    fn compose(self: &Rc<Self>, paths: &[PathBuf]) {
        let (format, level) = (self.prefs.borrow().format, self.prefs.borrow().level);
        let view = ComposeView::new(self, Compose::new(paths, format, level));
        self.show(Screen::Compose(view));
    }

    fn add_or_compose(self: &Rc<Self>, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }
        match self.compose_view() {
            Some(view) => view.add(paths),
            None => self.compose(paths),
        }
    }

    // ---- Travaux

    fn extract_each(self: &Rc<Self>, paths: Vec<PathBuf>, folder: Option<PathBuf>) {
        for path in paths {
            glib::spawn_future_local(self.clone().extract(path, Vec::new(), folder.clone(), None));
        }
    }

    pub async fn extract_from(self: Rc<Self>, view: Rc<ArchiveView>, entries: Vec<String>, choose: bool) {
        let folder = match choose {
            true => match self.pick_folder("Extraire vers").await {
                None => return,
                folder => folder,
            },
            false => None,
        };
        let path = view.archive.borrow().path.clone();
        self.extract(path, entries, folder, Some(view)).await;
    }

    /// Extrait tout, ou seulement `entries`. Sans dossier choisi : à côté de l'archive.
    async fn extract(self: Rc<Self>, path: PathBuf, entries: Vec<String>, folder: Option<PathBuf>, view: Option<Rc<ArchiveView>>) {
        let folder = folder.or_else(|| path.parent().map(Path::to_path_buf)).unwrap_or_else(glib::home_dir);
        let archive = path.clone();
        self.work(Kind::Extract, path, view, move |password| {
            Work::Extract(ExtractOptions {
                archive_path: archive.clone(),
                // Une sélection garde son arborescence, dans un dossier au nom de l'archive.
                target: ExtractTarget::Smart(folder.clone()),
                password,
                selected_entries: entries.clone(),
                single_file: false,
                conflict: ConflictPolicy::default(),
                threads: 0,
            })
        })
        .await;
    }

    pub async fn test_view(self: Rc<Self>, view: Rc<ArchiveView>) {
        let path = view.archive.borrow().path.clone();
        self.test(path, Some(view)).await;
    }

    async fn test(self: Rc<Self>, path: PathBuf, view: Option<Rc<ArchiveView>>) {
        let archive = path.clone();
        self.work(Kind::Test, path, view, move |password| Work::Test { archive: archive.clone(), password }).await;
    }

    pub async fn create(self: Rc<Self>, compose: Compose, remember: bool) {
        if compose.problem().is_some() {
            return;
        }
        if remember {
            self.change_prefs(|p| (p.format, p.level) = (compose.format, compose.level));
            self.go_home();
        }
        let options = compose.options(self.prefs.borrow().exclude_junk);
        self.work(Kind::Create, options.output_path.clone(), None, move |_| Work::Create(options.clone())).await;
    }

    async fn work(
        self: Rc<Self>,
        kind: Kind,
        path: PathBuf,
        view: Option<Rc<ArchiveView>>,
        request: impl Fn(Option<String>) -> Work,
    ) {
        let name = name_of(&path);
        let mut password = view.as_ref().and_then(|v| v.archive.borrow().password.clone());
        loop {
            let operation = Operation::new(kind, name.clone());
            self.add_operation(&operation);
            let result = operation.run(request(password.clone())).await;
            self.show_tray();
            match result {
                Ok(None) => return self.remove_operation(&operation),
                Ok(Some(summary)) => {
                    if let (Some(view), Some(password)) = (&view, password) {
                        view.set_password(password);
                    }
                    if kind == Kind::Create {
                        self.prefs.borrow_mut().add_recent(&summary.output_path);
                    }
                    self.notify(&operation);
                    if kind != Kind::Test && self.prefs.borrow().reveal_when_done {
                        self.reveal(&summary.output_path);
                    }
                    return;
                }
                Err(e) if e.needs_password() => {
                    self.remove_operation(&operation);
                    match self.ask_password(&name, e.code == "invalid_password").await {
                        Some(answer) => password = Some(answer),
                        None => return,
                    }
                }
                Err(_) => return self.notify(&operation),
            }
        }
    }

    fn is_working(&self) -> bool {
        self.operations.borrow().iter().any(|o| o.is_active())
    }

    fn add_operation(self: &Rc<Self>, operation: &Rc<Operation>) {
        operation.close.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            operation,
            move |_| this.remove_operation(&operation)
        ));
        operation.reveal.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            operation,
            move |_| {
                if let Some(path) = &*operation.output.borrow() {
                    this.reveal(path);
                }
            }
        ));
        self.tray.prepend(&operation.row);
        self.operations.borrow_mut().insert(0, operation.clone());
        self.show_tray();
    }

    fn remove_operation(&self, operation: &Rc<Operation>) {
        let known = self.operations.borrow().iter().any(|o| Rc::ptr_eq(o, operation));
        if known {
            self.operations.borrow_mut().retain(|o| !Rc::ptr_eq(o, operation));
            self.tray.remove(&operation.row);
        }
        self.show_tray();
    }

    /// Montre les travaux, et empêche la mise en veille tant qu'il y en a.
    fn show_tray(&self) {
        self.tray_scroller.set_visible(!self.operations.borrow().is_empty());
        let Some(application) = self.window.application() else { return };
        match (self.is_working(), self.inhibited.get()) {
            (true, 0) => {
                let flags = gtk::ApplicationInhibitFlags::SUSPEND;
                self.inhibited.set(application.inhibit(Some(&self.window), flags, Some("Travail en cours sur une archive")));
            }
            (false, cookie) if cookie != 0 => {
                application.uninhibit(cookie);
                self.inhibited.set(0);
            }
            _ => {}
        }
    }

    /// Prévient si la fenêtre n'est pas sous les yeux.
    fn notify(&self, operation: &Operation) {
        if self.window.is_active() {
            return;
        }
        if let Some(application) = self.window.application() {
            application.send_notification(None, &gio::Notification::new(&operation.title()));
        }
    }

    fn reveal(&self, path: &Path) {
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(path)));
        launcher.open_containing_folder(Some(&self.window), gio::Cancellable::NONE, |result| {
            if let Err(e) = result {
                eprintln!("RARAR : dossier non affiché : {e}");
            }
        });
    }

    /// Demande confirmation, puis attend que les fichiers incomplets soient effacés.
    async fn leave(self: Rc<Self>) {
        let dialog = adw::AlertDialog::new(
            Some("Quitter RARAR et arrêter le travail en cours ?"),
            Some("Les fichiers incomplets seront effacés. Les originaux ne changent pas."),
        );
        dialog.add_responses(&[("stay", "Continuer le travail"), ("leave", "Arrêter et quitter")]);
        dialog.set_response_appearance("leave", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("stay"));
        dialog.set_close_response("stay");
        if dialog.choose_future(Some(&self.window)).await != "leave" {
            return;
        }
        self.leaving.set(true);
        while self.is_working() {
            self.operations.borrow().iter().for_each(|o| o.cancel());
            glib::timeout_future(Duration::from_millis(20)).await;
        }
        self.window.close();
    }

    // ---- Mot de passe

    async fn ask_password(&self, name: &str, is_retry: bool) -> Option<String> {
        // Une seule question à la fois.
        while self.asking.get() {
            glib::timeout_future(Duration::from_millis(50)).await;
        }
        self.asking.set(true);
        let entry = adw::PasswordEntryRow::builder().title("Mot de passe").activates_default(true).build();
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
        list.append(&entry);
        let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
        content.append(&list);
        if is_retry {
            let wrong = hint("Mot de passe incorrect");
            wrong.set_css_classes(&["error"]);
            content.append(&wrong);
        }
        let dialog = adw::AlertDialog::new(Some("Mot de passe nécessaire"), Some(&format!("« {name} » est protégée.")));
        dialog.set_extra_child(Some(&content));
        dialog.add_responses(&[("cancel", "Annuler"), ("unlock", "Déverrouiller")]);
        dialog.set_response_appearance("unlock", adw::ResponseAppearance::Suggested);
        dialog.set_response_enabled("unlock", false);
        dialog.set_default_response(Some("unlock"));
        dialog.set_close_response("cancel");
        entry.connect_changed(glib::clone!(
            #[weak]
            dialog,
            move |entry| dialog.set_response_enabled("unlock", !entry.text().is_empty())
        ));
        dialog.set_focus(Some(&entry));
        self.window.present();
        let answer = dialog.choose_future(Some(&self.window)).await;
        self.asking.set(false);
        (answer == "unlock").then(|| entry.text().into())
    }

    /// Demande le mot de passe d'une archive ouverte, et le vérifie.
    pub async fn unlock(self: Rc<Self>, view: Rc<ArchiveView>) -> bool {
        // Le plus petit fichier chiffré suffit pour vérifier le mot de passe.
        let (path, name, probe) = {
            let archive = view.archive.borrow();
            let files = archive.tree.all.iter().filter(|i| i.encrypted && !i.is_link);
            let probe = files.min_by_key(|i| i.size.unwrap_or(u64::MAX)).map(|i| i.id.clone());
            (archive.path.clone(), archive.name(), probe)
        };
        let Some(probe) = probe else { return false };
        let mut is_retry = false;
        while let Some(password) = self.ask_password(&name, is_retry).await {
            match engine::preview(path.clone(), probe.clone(), Some(password.clone())).await {
                Ok(_) => {
                    view.set_password(password);
                    return true;
                }
                Err(e) if e.needs_password() => is_retry = true,
                Err(e) => {
                    self.show_error(format!("Impossible de lire « {name} »"), e.description()).await;
                    return false;
                }
            }
        }
        false
    }

    // ---- Ouvrir un fichier de l'archive

    pub async fn open_item(self: Rc<Self>, view: Rc<ArchiveView>, item: Item) {
        let name = item.name().to_owned();
        let refuse = self.show_error(
            "Extraire d’abord ce fichier".into(),
            format!("« {name} » peut agir sur cet ordinateur. RARAR ne le lance pas depuis une archive."),
        );
        if extracted::is_program(&name) {
            return refuse.await;
        }
        let locked = item.encrypted && view.archive.borrow().password.is_none();
        if locked && !self.clone().unlock(view.clone()).await {
            return;
        }
        let (path, password) = {
            let archive = view.archive.borrow();
            (archive.path.clone(), archive.password.clone())
        };
        let result = gio::spawn_blocking(move || {
            extracted::extract(&item, &path, password).map(|file| (extracted::looks_like_program(&file), file))
        });
        let title = format!("Impossible d’ouvrir « {name} »");
        match result.await.unwrap_or_else(|_| Err(Failure::internal())) {
            Ok((true, _)) => refuse.await,
            Ok((false, file)) => {
                let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(file)));
                match launcher.launch_future(Some(&self.window)).await {
                    Err(e) if !e.matches(gtk::DialogError::Dismissed) => {
                        self.show_error(title, "Aucune application installée ne sait ouvrir ce fichier.".into()).await;
                    }
                    _ => {}
                }
            }
            Err(e) => self.show_error(title, e.description()).await,
        }
    }

    // ---- Questions et choix de fichiers

    pub fn show_error(self: &Rc<Self>, title: String, message: String) -> impl Future<Output = ()> + 'static {
        let window = self.window.clone();
        async move {
            let dialog = adw::AlertDialog::new(Some(&title), Some(&message));
            dialog.add_response("ok", "OK");
            dialog.choose_future(Some(&window)).await;
        }
    }

    async fn pick_archive(&self) -> Option<PathBuf> {
        let archives = gtk::FileFilter::new();
        archives.set_name(Some("Archives"));
        for suffix in ["rar", "zip", "7z", "tar", "gz", "tgz", "zst", "zstd", "tzst"] {
            archives.add_suffix(suffix);
        }
        let all = gtk::FileFilter::new();
        all.set_name(Some("Tous les fichiers"));
        all.add_pattern("*");
        let filters = gio::ListStore::from_iter([archives, all]);
        let dialog = gtk::FileDialog::builder().title("Ouvrir une archive").modal(true).filters(&filters).build();
        dialog.open_future(Some(&self.window)).await.ok()?.path()
    }

    async fn pick_files(&self) -> Vec<PathBuf> {
        let dialog = gtk::FileDialog::builder().title("Choisir des fichiers à compresser").modal(true).build();
        let Ok(files) = dialog.open_multiple_future(Some(&self.window)).await else { return Vec::new() };
        files.iter::<gio::File>().flatten().filter_map(|f| f.path()).collect()
    }

    pub async fn pick_folder(&self, title: &str) -> Option<PathBuf> {
        let dialog = gtk::FileDialog::builder().title(title).modal(true).build();
        dialog.select_folder_future(Some(&self.window)).await.ok()?.path()
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}
