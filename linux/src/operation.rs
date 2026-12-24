//! Une compression, une extraction ou une vérification, avec sa progression.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{cairo, glib};
use rarar_core::OperationSummary;

use crate::engine::{Failure, Job, Request};
use crate::text;
use crate::theme;
use crate::views::{hint, icon_button, label_of};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Create,
    Extract,
    Test,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Running,
    Finished,
    Failed,
}

pub struct Operation {
    kind: Kind,
    name: String,
    state: Cell<State>,
    paused: Cell<bool>,
    job: RefCell<Option<Job>>,
    pub output: RefCell<Option<PathBuf>>,
    pub row: gtk::Box,
    icon: gtk::Image,
    title: gtk::Label,
    status: gtk::Label,
    progress: Progress,
    pause: gtk::Button,
    cancel: gtk::Button,
    pub reveal: gtk::Button,
    pub close: gtk::Button,
}

impl Operation {
    pub fn new(kind: Kind, name: String) -> Rc<Self> {
        let row = gtk::Box::builder().spacing(14).css_classes(["card", "travail"]).build();
        let icon = gtk::Image::builder().pixel_size(22).build();
        let title = gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .css_classes(["heading"])
            .build();
        let status = hint("");
        status.set_xalign(0.0);
        let progress = Progress::new(kind);
        let center = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        center.append(&title);
        center.append(&progress.widget);
        center.append(&status);
        row.append(&icon);
        row.append(&center);
        let pause = icon_button("media-playback-pause-symbolic", "Mettre en pause");
        let cancel = icon_button("process-stop-symbolic", "Annuler et effacer le travail incomplet");
        let reveal = icon_button("folder-open-symbolic", "Afficher dans le dossier");
        let close = icon_button("window-close-symbolic", "Fermer");
        for button in [&pause, &cancel, &reveal, &close] {
            row.append(button);
        }
        let this = Rc::new(Self {
            kind,
            name,
            state: Cell::new(State::Running),
            paused: Cell::new(false),
            job: RefCell::default(),
            output: RefCell::default(),
            row,
            icon,
            title,
            status,
            progress,
            pause,
            cancel,
            reveal,
            close,
        });
        this.pause.connect_clicked(glib::clone!(
            #[weak]
            this,
            move |_| this.toggle_pause()
        ));
        this.cancel.connect_clicked(glib::clone!(
            #[weak]
            this,
            move |_| this.cancel()
        ));
        this.show_state();
        this
    }

    pub fn is_active(&self) -> bool {
        self.state.get() == State::Running
    }

    pub fn title(&self) -> String {
        self.title.text().into()
    }

    /// Fait le travail et rend son résultat, `None` après une annulation.
    pub async fn run(&self, request: Request) -> Result<Option<OperationSummary>, Failure> {
        self.job.replace(Some(Job::start(request)));
        let outcome = loop {
            let step = self.job.borrow().as_ref().map(|job| (job.outcome(), job.progress()));
            let Some((outcome, progress)) = step else { break Err(Failure::internal()) };
            if let Some(outcome) = outcome {
                break outcome;
            }
            self.status.set_text(&text::status(&progress));
            self.status.set_tooltip_text(Some(progress.current_file.as_str()).filter(|f| !f.is_empty()));
            self.progress.set(progress.percent.map(|p| p / 100.0), progress.paused);
            glib::timeout_future(Duration::from_millis(100)).await;
        };
        self.job.replace(None);
        match &outcome {
            Ok(summary) => {
                self.state.set(State::Finished);
                self.output.replace(Some(summary.output_path.clone()));
                self.status.set_text(&text::summary(summary));
                self.status.set_tooltip_text(None);
            }
            Err(failure) => {
                self.state.set(State::Failed);
                self.status.set_text(&failure.description());
                self.status.set_tooltip_text(Some(&failure.detail));
            }
        }
        self.show_state();
        match outcome {
            Err(e) if e.code == "cancelled" => Ok(None),
            other => other.map(Some),
        }
    }

    fn toggle_pause(&self) {
        let paused = !self.paused.get();
        if let Some(job) = &*self.job.borrow() {
            job.set_paused(paused);
            self.paused.set(paused);
        }
        self.show_state();
    }

    pub fn cancel(&self) {
        if let Some(job) = &*self.job.borrow() {
            job.cancel();
        }
    }

    fn show_state(&self) {
        let (state, name) = (self.state.get(), &self.name);
        // Le nom retenu : l'archive est numérotée si le nom était déjà pris.
        let made = self.output.borrow().as_ref().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
        self.title.set_text(&match (self.kind, state) {
            (Kind::Create, State::Running) => format!("Compression de {name}"),
            (Kind::Create, State::Finished) => format!("{} est prête", made.as_ref().unwrap_or(name)),
            (Kind::Create, State::Failed) => format!("Compression impossible : {name}"),
            (Kind::Extract, State::Running) => format!("Extraction de {name}"),
            (Kind::Extract, State::Finished) => format!("{name} est extraite"),
            (Kind::Extract, State::Failed) => format!("Extraction impossible : {name}"),
            (Kind::Test, State::Running) => format!("Vérification de {name}"),
            (Kind::Test, State::Finished) => format!("{name} est intacte"),
            (Kind::Test, State::Failed) => format!("{name} a un problème"),
        });
        let (icon, class) = match (state, self.kind) {
            (State::Finished, _) => ("object-select-symbolic", "success"),
            (State::Failed, _) => ("dialog-warning-symbolic", "error"),
            (_, Kind::Create) => ("package-x-generic-symbolic", "accent"),
            (_, Kind::Extract) => ("folder-download-symbolic", "accent"),
            (_, Kind::Test) => ("system-search-symbolic", "accent"),
        };
        self.icon.set_icon_name(Some(icon));
        self.icon.set_css_classes(&[class]);
        let active = self.is_active();
        self.progress.widget.set_visible(active);
        self.pause.set_visible(active);
        self.cancel.set_visible(active);
        self.close.set_visible(!active);
        self.reveal.set_visible(state == State::Finished && self.kind != Kind::Test);
        let (icon, label) = match self.paused.get() {
            true => ("media-playback-start-symbolic", "Reprendre"),
            false => ("media-playback-pause-symbolic", "Mettre en pause"),
        };
        self.pause.set_icon_name(icon);
        label_of(&self.pause, label);
    }
}

/// La signature de RARAR : une compression avance des deux bords vers le centre, comme les flèches du
/// logo ; une extraction s'ouvre du centre vers les bords.
struct Progress {
    widget: gtk::Stack,
    known: gtk::DrawingArea,
    unknown: gtk::ProgressBar,
    value: Rc<Cell<(f64, bool)>>,
}

impl Progress {
    fn new(kind: Kind) -> Self {
        let value = Rc::new(Cell::new((0.0, false)));
        let known = gtk::DrawingArea::builder().content_height(6).valign(gtk::Align::Center).build();
        let shown = value.clone();
        known.set_draw_func(move |_, context, width, height| {
            let (value, paused) = shown.get();
            // Un dessin raté n'empêche pas le travail.
            let _ = draw(context, kind, value, paused, f64::from(width), f64::from(height));
        });
        let unknown = gtk::ProgressBar::builder().valign(gtk::Align::Center).pulse_step(0.06).build();
        let widget = gtk::Stack::new();
        widget.add_child(&unknown);
        widget.add_child(&known);
        Self { widget, known, unknown, value }
    }

    fn set(&self, value: Option<f64>, paused: bool) {
        match value {
            Some(value) => {
                self.value.set((value.clamp(0.0, 1.0), paused));
                self.widget.set_visible_child(&self.known);
                self.known.queue_draw();
            }
            None => {
                self.widget.set_visible_child(&self.unknown);
                if !paused {
                    self.unknown.pulse();
                }
            }
        }
    }
}

fn draw(c: &cairo::Context, kind: Kind, value: f64, paused: bool, width: f64, height: f64) -> Result<(), cairo::Error> {
    // Couleurs relevées dans le logo.
    let dark = adw::StyleManager::default().is_dark();
    let (start, end, track) = match (theme::current(), dark) {
        (Some(t), _) => (theme::rgb(t.signature[0]), theme::rgb(t.signature[1]), (f64::from(u8::from(t.dark)), 0.18)),
        (None, true) => ((0.424, 0.490, 1.0), (0.349, 0.780, 0.910), (1.0, 0.18)),
        (None, false) => ((0.231, 0.310, 0.878), (0.122, 0.639, 0.788), (0.0, 0.12)),
    };
    let bar = |x: f64, w: f64| {
        let r = (height / 2.0).min(w / 2.0);
        c.new_sub_path();
        c.arc(x + w - r, height / 2.0, r, -std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
        c.arc(x + r, height / 2.0, r, std::f64::consts::FRAC_PI_2, 3.0 * std::f64::consts::FRAC_PI_2);
        c.close_path();
    };
    c.set_source_rgba(track.0, track.0, track.0, track.1);
    bar(0.0, width);
    c.fill()?;
    let alpha = if paused { 0.45 } else { 1.0 };
    let part = |x: f64, w: f64, from: f64, to: f64| {
        if w < 0.5 {
            return Ok(());
        }
        let gradient = cairo::LinearGradient::new(from, 0.0, to, 0.0);
        gradient.add_color_stop_rgba(0.0, start.0, start.1, start.2, alpha);
        gradient.add_color_stop_rgba(1.0, end.0, end.1, end.2, alpha);
        c.set_source(&gradient)?;
        bar(x, w);
        c.fill()
    };
    let half = width * value / 2.0;
    match kind {
        Kind::Create => {
            part(0.0, half, 0.0, half)?;
            part(width - half, half, width, width - half)
        }
        Kind::Extract => {
            part(width / 2.0 - half, half, width / 2.0 - half, width / 2.0)?;
            part(width / 2.0, half, width / 2.0 + half, width / 2.0)
        }
        Kind::Test => part(0.0, half * 2.0, 0.0, half * 2.0),
    }
}
