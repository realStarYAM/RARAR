use rarar_ffi::*;
use serde_json::{Value, json};
use std::ffi::{CStr, CString, c_char};
use std::fs;
use std::path::Path;
use std::ptr;
use std::time::{Duration, Instant};

fn take(s: *mut c_char) -> Value {
    assert!(!s.is_null());
    // SAFETY: chaîne rendue par la bibliothèque, libérée une seule fois.
    unsafe {
        let v = serde_json::from_slice(CStr::from_ptr(s).to_bytes()).unwrap();
        rarar_string_free(s);
        v
    }
}

struct Job(*mut RararJob);

impl Job {
    fn start(request: Value) -> Self {
        let r = CString::new(request.to_string()).unwrap();
        // SAFETY: chaîne valide pendant l'appel.
        Self(unsafe { rarar_job_start(r.as_ptr()) })
    }
    fn poll(&self) -> Value {
        // SAFETY: travail vivant.
        take(unsafe { rarar_job_poll(self.0) })
    }
    fn wait(&self) -> Value {
        let start = Instant::now();
        loop {
            let v = self.poll();
            if !["running", "paused"].contains(&v["state"].as_str().unwrap()) {
                return v;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "{v}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: libéré une seule fois.
        unsafe { rarar_job_free(self.0) }
    }
}

fn list(path: &Path, password: Option<&str>) -> Value {
    let path = CString::new(path.to_str().unwrap()).unwrap();
    let password = password.map(|p| CString::new(p).unwrap());
    // SAFETY: chaînes valides pendant l'appel.
    take(unsafe { rarar_list(path.as_ptr(), password.as_ref().map_or(ptr::null(), |p| p.as_ptr())) })
}

#[test]
fn full_cycle() {
    let t = tempfile::TempDir::new().unwrap();
    let src = t.path().join("été.txt");
    fs::write(&src, "bonjour ".repeat(1000)).unwrap();
    let archive = t.path().join("a.7z");
    let create = |password: &str| {
        json!({"kind": "create", "options": {"inputs": [src], "outputPath": archive, "format": "7z",
            "level": "normal", "password": password, "excludeJunk": true}})
    };
    let done = Job::start(create("clé")).wait();
    assert_eq!(done["state"], "finished", "{done}");
    assert_eq!(done["progress"]["percent"], 100.0);
    assert_eq!(done["summary"]["filesProcessed"], 1);

    assert_eq!(list(&archive, None)["error"]["code"], "password_required");
    assert_eq!(list(&archive, Some("non"))["error"]["code"], "invalid_password");
    assert_eq!(list(&archive, Some("clé"))["ok"]["entries"][0]["path"], "été.txt");

    let out = t.path().join("out");
    let extract = |password: &str| {
        json!({"kind": "extract", "options": {"archivePath": archive, "password": password,
            "target": {"mode": "smart", "path": out}, "conflict": "keep_both"}})
    };
    let bad = Job::start(extract("non")).wait();
    assert_eq!((&bad["state"], &bad["error"]["code"]), (&json!("failed"), &json!("invalid_password")));
    let done = Job::start(extract("clé")).wait();
    assert_eq!(done["summary"]["outputPath"], json!(out.join("été.txt")));
    let test = Job::start(json!({"kind": "test", "options": {"archivePath": archive, "password": "clé"}}));
    assert_eq!(test.wait()["state"], "finished");
}

#[test]
fn pause_resume_cancel_and_free_while_running() {
    let t = tempfile::TempDir::new().unwrap();
    let src = t.path().join("gros.bin");
    let mut x = 1u64;
    let data: Vec<u8> = (0..8 << 20)
        .flat_map(|_| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 32).to_le_bytes()
        })
        .collect();
    fs::write(&src, data).unwrap();
    let request = |n: u32| {
        json!({"kind": "create", "options": {"inputs": [src], "format": "7z", "level": "maximum",
            "outputPath": t.path().join(format!("{n}.7z"))}})
    };
    let job = Job::start(request(1));
    std::thread::sleep(Duration::from_millis(100));
    // SAFETY: travail vivant.
    unsafe { rarar_job_set_paused(job.0, 1) };
    assert_eq!(job.poll()["state"], "paused");
    assert_eq!(job.poll()["progress"]["paused"], true);
    // SAFETY: idem.
    unsafe { rarar_job_set_paused(job.0, 0) };
    assert_eq!(job.poll()["state"], "running");
    // Annuler pendant une pause doit marcher aussi.
    // SAFETY: idem.
    unsafe {
        rarar_job_set_paused(job.0, 1);
        rarar_job_cancel(job.0);
    }
    assert_eq!(job.wait()["state"], "cancelled");
    drop(job);

    // Libérer un travail en cours l'arrête proprement.
    drop(Job::start(request(2)));
    let left: Vec<_> = fs::read_dir(t.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, ["gros.bin"]);
}

#[test]
fn bad_input_never_crashes() {
    assert_eq!(Job::start(json!({"kind": "inconnu"})).wait()["error"]["code"], "invalid_input");
    // SAFETY: les pointeurs nuls sont permis partout.
    unsafe {
        assert_eq!(take(rarar_list(ptr::null(), ptr::null()))["error"]["code"], "invalid_input");
        let job = rarar_job_start(ptr::null());
        assert!(!job.is_null());
        rarar_job_free(job);
        assert!(rarar_job_poll(ptr::null()).is_null());
        rarar_job_set_paused(ptr::null(), 1);
        rarar_job_cancel(ptr::null());
        rarar_job_free(ptr::null_mut());
        rarar_string_free(ptr::null_mut());
        assert_eq!(CStr::from_ptr(rarar_version()).to_str().unwrap(), env!("CARGO_PKG_VERSION"));
    }
}

#[test]
fn preview_stays_in_memory() {
    let t = tempfile::TempDir::new().unwrap();
    let file = t.path().join("été.txt");
    fs::write(&file, "bonjour").unwrap();
    let zip = t.path().join("a.zip");
    let made = Job::start(json!({"kind": "create", "options": {
        "inputs": [file], "outputPath": zip, "format": "zip", "password": "secret"
    }}));
    assert_eq!(made.wait()["state"], "finished");
    let path = CString::new(zip.to_str().unwrap()).unwrap();
    let ask = |entry: &str, password: Option<&str>| {
        let entry = CString::new(entry).unwrap();
        let password = password.map(|p| CString::new(p).unwrap());
        // SAFETY: chaînes valides pendant l'appel.
        take(unsafe {
            rarar_preview(path.as_ptr(), entry.as_ptr(), password.as_ref().map_or(ptr::null(), |p| p.as_ptr()))
        })
    };
    assert_eq!(ask("été.txt", Some("secret"))["ok"]["text"], "bonjour");
    assert_eq!(ask("été.txt", None)["error"]["code"], "password_required");
    assert_eq!(ask("absent", Some("secret"))["error"]["code"], "entry_not_found");
    // SAFETY: les pointeurs nuls sont acceptés.
    let none = take(unsafe { rarar_preview(ptr::null(), ptr::null(), ptr::null()) });
    assert_eq!(none["error"]["code"], "invalid_input");
}

#[test]
fn themes_are_listed() {
    let themes = take(rarar_themes());
    let themes = themes.as_array().unwrap();
    assert_eq!(themes.len(), 25);
    for t in themes {
        assert!(t["id"].is_string() && t["onAccent"].is_string() && t["dark"].is_boolean(), "{t}");
        assert_eq!((t["background"].as_array().unwrap().len(), t["signature"].as_array().unwrap().len()), (3, 2));
    }
}
