//! Glisser des éléments hors de l'archive : ils ne sont extraits que si la cible les demande.

use std::cell::RefCell;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};

use crate::engine::Failure;
use crate::extracted;
use crate::tree::Item;

const MIME: &str = "text/uri-list";

#[derive(Default, Clone)]
enum State {
    #[default]
    Waiting,
    Working,
    Done(Result<String, Failure>),
}

#[derive(Default)]
pub struct Source {
    items: Vec<Item>,
    archive: PathBuf,
    password: Option<String>,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct ArchiveContent {
        pub(super) source: RefCell<Source>,
        pub(super) state: RefCell<State>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ArchiveContent {
        const NAME: &'static str = "RararArchiveContent";
        type Type = super::ArchiveContent;
        type ParentType = gdk::ContentProvider;
    }

    impl ObjectImpl for ArchiveContent {}

    impl ContentProviderImpl for ArchiveContent {
        fn formats(&self) -> gdk::ContentFormats {
            gdk::ContentFormats::new(&[MIME])
        }

        fn write_mime_type_future(
            &self,
            _: &str,
            stream: &gio::OutputStream,
            priority: glib::Priority,
        ) -> Pin<Box<dyn Future<Output = Result<(), glib::Error>> + 'static>> {
            let (content, stream) = (self.obj().clone(), stream.clone());
            Box::pin(async move {
                let list = content.extract().await.map_err(|e| glib::Error::new(gio::IOErrorEnum::Failed, &e.detail))?;
                stream.write_all_future(list.into_bytes(), priority).await.map(drop).map_err(|(_, e)| e)
            })
        }
    }
}

glib::wrapper! {
    pub struct ArchiveContent(ObjectSubclass<imp::ArchiveContent>) @extends gdk::ContentProvider;
}

impl ArchiveContent {
    pub fn new(items: Vec<Item>, archive: PathBuf, password: Option<String>) -> Self {
        let content: Self = glib::Object::new();
        content.imp().source.replace(Source { items, archive, password });
        content
    }

    /// Rend la liste d'adresses. Une cible peut la demander plusieurs fois : une seule extraction.
    async fn extract(&self) -> Result<String, Failure> {
        loop {
            let state = self.imp().state.borrow().clone();
            match state {
                State::Done(result) => return result,
                State::Working => glib::timeout_future(Duration::from_millis(30)).await,
                State::Waiting => break,
            }
        }
        self.imp().state.replace(State::Working);
        let Source { items, archive, password } = self.imp().source.take();
        let result = gio::spawn_blocking(move || {
            let mut list = String::new();
            for item in &items {
                match extracted::extract(item, &archive, password.clone()) {
                    Ok(path) => list += &format!("{}\r\n", gio::File::for_path(path).uri()),
                    // Un lien ne donne rien à déposer ; les autres éléments, si.
                    Err(e) if e == Failure::not_extracted() => {}
                    Err(e) => return Err(e),
                }
            }
            if list.is_empty() { Err(Failure::not_extracted()) } else { Ok(list) }
        })
        .await
        .unwrap_or_else(|_| Err(Failure::internal()));
        self.imp().state.replace(State::Done(result.clone()));
        result
    }
}
