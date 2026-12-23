//! Partie COM : `IExplorerCommand`, compris par le menu classique comme par celui de Windows 11.

use crate::menu::{self, Action};
use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_NOTIMPL, E_POINTER, HINSTANCE, HMODULE, S_FALSE, S_OK,
};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows::Win32::UI::Shell::{
    ECF_DEFAULT, ECF_HASSUBCOMMANDS, ECS_ENABLED, ECS_HIDDEN, IEnumExplorerCommand, IEnumExplorerCommand_Impl,
    IExplorerCommand, IExplorerCommand_Impl, IShellItemArray, SHStrDupW, SIGDN_FILESYSPATH,
};
use windows_core::{BOOL, GUID, HRESULT, HSTRING, IUnknown, Interface, PWSTR, Ref, Result, implement};

/// À garder identique dans `windows/RARAR/Support/ShellIntegration.cs` et `windows/msix/AppxManifest.xml`.
const CLSID: GUID = GUID::from_u128(0x7E0B8C52_3D7A_4B7E_9C1F_52A4E1D0A7A2);

static MODULE: AtomicUsize = AtomicUsize::new(0);
/// Objets vivants : l'Explorateur ne décharge la bibliothèque que lorsqu'il n'en reste aucun.
static ALIVE: AtomicU32 = AtomicU32::new(0);

struct Alive;

impl Alive {
    fn new() -> Self {
        ALIVE.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        ALIVE.fetch_sub(1, Ordering::Relaxed);
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: HINSTANCE, reason: u32, _: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        MODULE.store(module.0 as usize, Ordering::Relaxed);
    }
    true.into()
}

#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if ALIVE.load(Ordering::Relaxed) == 0 { S_OK } else { S_FALSE }
}

/// # Safety
/// Appelée par COM, avec des pointeurs valides.
#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(class: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if class.is_null() || iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    // SAFETY: pointeurs vérifiés, et valides d'après le contrat de COM.
    unsafe {
        *out = std::ptr::null_mut();
        if *class != CLSID {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        IUnknown::from(Factory(Alive::new())).query(iid, out)
    }
}

#[implement(IClassFactory)]
struct Factory(#[allow(dead_code)] Alive);

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if iid.is_null() || out.is_null() {
            return Err(E_POINTER.into());
        }
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        // SAFETY: pointeurs vérifiés ci-dessus.
        unsafe { IUnknown::from(MenuItem::new(None)).query(iid, out).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() { ALIVE.fetch_add(1, Ordering::Relaxed) } else { ALIVE.fetch_sub(1, Ordering::Relaxed) };
        Ok(())
    }
}

/// Le titre « RARAR » (`None`), ou l'une des actions de son sous-menu.
#[implement(IExplorerCommand)]
struct MenuItem {
    action: Option<Action>,
    _alive: Alive,
}

impl MenuItem {
    fn new(action: Option<Action>) -> Self {
        Self { action, _alive: Alive::new() }
    }
}

fn library() -> OsString {
    let mut buffer = vec![0u16; 32768];
    let module = HMODULE(MODULE.load(Ordering::Relaxed) as *mut c_void);
    // SAFETY: le tampon est valide, et sa taille transmise.
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    OsString::from_wide(&buffer[..len])
}

/// Chaîne allouée comme l'Explorateur l'attend : c'est lui qui la libère.
fn text(s: &str) -> Result<PWSTR> {
    // SAFETY: la chaîne vit pendant l'appel, qui en fait une copie.
    unsafe { SHStrDupW(&HSTRING::from(s)) }
}

/// Chemins choisis, dans la limite de `max`. Les éléments sans chemin (corbeille…) sont ignorés.
fn paths(items: Ref<IShellItemArray>, max: u32) -> Vec<PathBuf> {
    let Some(items) = items.as_ref() else { return Vec::new() };
    // SAFETY: objets COM vivants pendant l'appel ; chaque chaîne reçue est libérée une fois.
    unsafe {
        let count = items.GetCount().unwrap_or(0).min(max);
        (0..count)
            .filter_map(|i| {
                let name = items.GetItemAt(i).ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                let path = OsString::from_wide(name.as_wide());
                CoTaskMemFree(Some(name.0.cast()));
                Some(PathBuf::from(path))
            })
            .collect()
    }
}

/// De quoi décider du menu, sans le ralentir quand des milliers de fichiers sont choisis.
const SAMPLE: u32 = 64;

impl IExplorerCommand_Impl for MenuItem_Impl {
    fn GetTitle(&self, items: Ref<IShellItemArray>) -> Result<PWSTR> {
        match self.action {
            None => text("RARAR"),
            Some(action) => text(&action.title(&paths(items, 2))),
        }
    }

    fn GetIcon(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        match self.action {
            None => text(&format!("{},0", menu::app_beside(library()).display())),
            Some(_) => Err(E_NOTIMPL.into()),
        }
    }

    fn GetToolTip(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        let offset = self.action.map_or(0, |a| 1 + a as u128);
        Ok(GUID::from_u128(CLSID.to_u128() + offset))
    }

    fn GetState(&self, items: Ref<IShellItemArray>, _: BOOL) -> Result<u32> {
        let files = paths(items, SAMPLE);
        let visible = self.action.map_or(!files.is_empty(), |a| a.is_visible(&files));
        Ok(if visible { ECS_ENABLED.0 } else { ECS_HIDDEN.0 } as u32)
    }

    fn Invoke(&self, items: Ref<IShellItemArray>, _: Ref<IBindCtx>) -> Result<()> {
        let Some(action) = self.action else { return Ok(()) };
        let files = paths(items, u32::MAX);
        menu::launch(&menu::app_beside(library()), action, &files).map_err(|_| E_FAIL.into())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(if self.action.is_none() { ECF_HASSUBCOMMANDS.0 } else { ECF_DEFAULT.0 } as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        match self.action {
            None => Ok(SubMenu { next: AtomicUsize::new(0), _alive: Alive::new() }.into()),
            Some(_) => Err(E_NOTIMPL.into()),
        }
    }
}

#[implement(IEnumExplorerCommand)]
struct SubMenu {
    next: AtomicUsize,
    _alive: Alive,
}

impl IEnumExplorerCommand_Impl for SubMenu_Impl {
    fn Next(&self, count: u32, out: *mut Option<IExplorerCommand>, fetched: *mut u32) -> HRESULT {
        if out.is_null() {
            return E_POINTER;
        }
        let mut done = 0;
        while done < count {
            let Some(action) = Action::ALL.get(self.next.fetch_add(1, Ordering::Relaxed)) else { break };
            // SAFETY: l'appelant fournit `count` emplacements non initialisés.
            unsafe { out.add(done as usize).write(Some(MenuItem::new(Some(*action)).into())) };
            done += 1;
        }
        if !fetched.is_null() {
            // SAFETY: pointeur vérifié.
            unsafe { fetched.write(done) };
        }
        if done == count { S_OK } else { S_FALSE }
    }

    fn Skip(&self, count: u32) -> Result<()> {
        self.next.fetch_add(count as usize, Ordering::Relaxed);
        Ok(())
    }

    fn Reset(&self) -> Result<()> {
        self.next.store(0, Ordering::Relaxed);
        Ok(())
    }

    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        let next = AtomicUsize::new(self.next.load(Ordering::Relaxed));
        Ok(SubMenu { next, _alive: Alive::new() }.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHCreateShellItemArrayFromIDLists};

    /// Parcourt le menu comme le fait l'Explorateur, de la fabrique COM jusqu'aux titres.
    #[test]
    fn explorer_can_walk_the_menu() {
        let t = tempfile::TempDir::new().unwrap();
        let file = t.path().join("été.zip");
        std::fs::write(&file, "x").unwrap();
        // SAFETY: appels COM dans l'ordre documenté, sur des objets vivants.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
            let id = ILCreateFromPathW(&HSTRING::from(file.as_os_str()));
            let items = SHCreateShellItemArrayFromIDLists(&[id.cast_const()]).unwrap();
            ILFree(Some(id));

            let mut factory: Option<IClassFactory> = None;
            DllGetClassObject(&CLSID, &IClassFactory::IID, (&raw mut factory).cast()).unwrap();
            let factory = factory.unwrap();
            let root: IExplorerCommand = factory.CreateInstance(None).unwrap();
            assert_eq!(DllCanUnloadNow(), S_FALSE);
            let title = |c: &IExplorerCommand| {
                let s = c.GetTitle(&items).unwrap();
                let text = s.to_string().unwrap();
                CoTaskMemFree(Some(s.0.cast()));
                text
            };
            assert_eq!(title(&root), "RARAR");
            assert_eq!(root.GetFlags().unwrap(), ECF_HASSUBCOMMANDS.0 as u32);
            assert_eq!(root.GetState(&items, true).unwrap(), ECS_ENABLED.0 as u32);

            let list = root.EnumSubCommands().unwrap();
            let mut titles = Vec::new();
            loop {
                let mut one = [None];
                let mut fetched = 0;
                if list.Next(&mut one, Some(&mut fetched)) != S_OK {
                    break;
                }
                let command = one[0].take().unwrap();
                assert_eq!(command.GetState(&items, true).unwrap(), ECS_ENABLED.0 as u32);
                titles.push(title(&command));
            }
            assert_eq!(titles, [
                "Ouvrir avec RARAR", "Extraire ici", "Extraire vers…", "Vérifier",
                "Compresser en « été.zip »", "Compresser en « été.7z »", "Compresser avec des options…",
            ]);
            drop((list, root, factory));
            assert_eq!(DllCanUnloadNow(), S_OK);
        }
    }
}
