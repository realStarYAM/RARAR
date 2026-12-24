//! Menu « RARAR » de l'Explorateur. N'existe que sous Windows.
//!
//! Cette bibliothèque est chargée par l'Explorateur : elle reste donc minuscule, n'ouvre aucune
//! archive et ne fait que lancer `RARAR.exe`, rangé à côté d'elle.
#![cfg(windows)]

pub mod menu;
mod server;
