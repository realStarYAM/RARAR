//! Structures d'UnRAR, telles que `dll.hpp` les définit.
//!
//! Cet en-tête les déclare sous `#pragma pack(push, 1)`, donc sans aucun octet de remplissage.
//! La crate `unrar_sys` 0.5.8 l'oublie : à partir de `CmtBuf`, tous ses champs sont décalés de
//! 4 octets en 64 bits. Dates fausses, et plantage dès qu'une archive contient un lien. On garde
//! donc ses fonctions, mais pas ses structures.

use libc::{c_char, c_int, c_uint, wchar_t};
use std::ffi::c_void;
use unrar_sys as sys;

// UnRAR lit le registre et tire des nombres aléatoires, mais sa crate oublie cette bibliothèque.
#[cfg(windows)]
#[link(name = "advapi32")]
unsafe extern "C" {}

pub type Callback = extern "C" fn(sys::UINT, sys::LPARAM, sys::LPARAM, sys::LPARAM) -> c_int;

#[repr(C, packed)]
pub struct OpenData {
    pub arc_name: *const c_char,
    pub arc_name_w: *const wchar_t,
    pub open_mode: c_uint,
    pub open_result: c_uint,
    pub cmt_buf: *mut c_char,
    pub cmt_buf_size: c_uint,
    pub cmt_size: c_uint,
    pub cmt_state: c_uint,
    pub flags: c_uint,
    pub callback: Option<Callback>,
    pub user_data: sys::LPARAM,
    pub op_flags: c_uint,
    pub cmt_buf_w: *mut wchar_t,
    pub reserved: [c_uint; 25],
}

#[repr(C, packed)]
pub struct HeaderData {
    pub arc_name: [c_char; 1024],
    pub arc_name_w: [wchar_t; 1024],
    pub file_name: [c_char; 1024],
    pub file_name_w: [wchar_t; 1024],
    pub flags: c_uint,
    pub pack_size: c_uint,
    pub pack_size_high: c_uint,
    pub unp_size: c_uint,
    pub unp_size_high: c_uint,
    pub host_os: c_uint,
    pub file_crc: c_uint,
    pub file_time: c_uint,
    pub unp_ver: c_uint,
    pub method: c_uint,
    pub file_attr: c_uint,
    pub cmt_buf: *mut c_char,
    pub cmt_buf_size: c_uint,
    pub cmt_size: c_uint,
    pub cmt_state: c_uint,
    pub dict_size: c_uint,
    pub hash_type: c_uint,
    pub hash: [c_char; 32],
    pub redir_type: c_uint,
    pub redir_name: *mut wchar_t,
    pub redir_name_size: c_uint,
    pub dir_target: c_uint,
    pub mtime_low: c_uint,
    pub mtime_high: c_uint,
    pub ctime_low: c_uint,
    pub ctime_high: c_uint,
    pub atime_low: c_uint,
    pub atime_high: c_uint,
    pub arc_name_ex: *mut wchar_t,
    pub arc_name_ex_size: c_uint,
    pub file_name_ex: *mut wchar_t,
    pub file_name_ex_size: c_uint,
    pub reserved: [c_uint; 982],
}

// Valeurs relevées en compilant `dll.hpp` avec clang.
#[cfg(all(unix, target_pointer_width = "64"))]
const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<OpenData>() == 176 && offset_of!(OpenData, cmt_buf_w) == 68);
    assert!(size_of::<HeaderData>() == 14340);
    assert!(offset_of!(HeaderData, cmt_buf) == 10284);
    assert!(offset_of!(HeaderData, redir_name) == 10348);
    assert!(offset_of!(HeaderData, mtime_low) == 10364);
    assert!(offset_of!(HeaderData, reserved) == 10412);
};

/// Ouvre une archive ; le résultat est dans `data.open_result`.
///
/// # Safety
/// Les pointeurs de `data` doivent être nuls ou valides, et `user_data` le rester jusqu'à la
/// fermeture de l'archive.
pub unsafe fn open(data: &mut OpenData) -> *const sys::Handle {
    let data: *mut OpenData = data;
    // SAFETY: même disposition mémoire que la structure C++, ce que l'autre n'a pas.
    unsafe { sys::RAROpenArchiveEx(data.cast::<c_void>().cast()) }
}

/// # Safety
/// `handle` doit être une archive ouverte, et les tampons de `data` valides.
pub unsafe fn read_header(handle: *const sys::Handle, data: &mut HeaderData) -> c_int {
    let data: *mut HeaderData = data;
    // SAFETY: voir `open`.
    unsafe { sys::RARReadHeaderEx(handle, data.cast::<c_void>().cast()) }
}
