use crate::i18n::trf;
use std::path::Path;

use windows::ApplicationModel::Package;
use windows::Foundation::Uri;
use windows::Management::Deployment::{AddPackageOptions, PackageManager};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, WAIT_TIMEOUT};
use windows::Win32::Security::Cryptography::{
    CERT_CONTEXT, CERT_FIND_EXISTING, CERT_FIND_SUBJECT_STR_W, CERT_OPEN_STORE_FLAGS, CERT_STORE_ADD_REPLACE_EXISTING, CERT_STORE_OPEN_EXISTING_FLAG, CERT_STORE_PROV_SYSTEM_W,
    CERT_STORE_READONLY_FLAG, CERT_SYSTEM_STORE_LOCAL_MACHINE, CertAddEncodedCertificateToStore, CertCloseStore, CertCompareCertificateName, CertOpenStore, CertCreateCertificateContext, CertDeleteCertificateFromStore,
    CertDuplicateCertificateContext, CertFindCertificateInStore, CertFreeCertificateContext, HCERTSTORE, PKCS_7_ASN_ENCODING, X509_ASN_ENCODING,
};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::core::{Error, HRESULT, HSTRING, PCWSTR, Result, w};

use crate::brand::before;
use crate::log;

struct Signed {
    package: &'static [u8],
    certificate: &'static [u8],
}

fn ours() -> &'static Signed {
    &Signed { package: include_bytes!("../../package/adareva.msix"), certificate: include_bytes!("../../package/adareva.cer") }
}

const NAME: &str = "Adareva.Personal";
const PUBLISHER: &str = "CN=Adareva Personal";
const VERSION: (u16, u16, u16, u16) = (1, 0, 0, 0);
const SUBJECT: PCWSTR = w!("Adareva Personal");

const NAMED: &[u8] = b"packageName=\"Adareva.";
const APP: &[u8; 8] = b"Personal";
const SETUP: &[u8; 8] = b"SetupApp";

pub fn belonging(program: &[u8], app: bool) -> std::result::Result<Vec<u8>, String> {
    let name = NAMED.len()..NAMED.len() + APP.len();
    let is_name = |w: &[u8]| w.starts_with(NAMED) && w.ends_with(b"\"") && (w[name.clone()] == *APP || w[name.clone()] == *SETUP);
    let places: Vec<usize> = program.windows(name.end + 1).enumerate().filter(|(_, w)| is_name(w)).map(|(i, _)| i + name.start).collect();
    let &[at] = &places[..] else { return Err(trf("This file isn't whole ({} names)", &[&places.len()])) };
    let mut out = program.to_vec();
    out[at..at + APP.len()].copy_from_slice(if app { APP } else { SETUP });
    Ok(out)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Done,
    Declined,
    Failed(String),
}

struct Store(HCERTSTORE);

impl Store {
    fn open(write: bool) -> Result<Store> {
        let how = CERT_SYSTEM_STORE_LOCAL_MACHINE | CERT_STORE_OPEN_EXISTING_FLAG.0 | if write { 0 } else { CERT_STORE_READONLY_FLAG.0 };
        let name = w!("TrustedPeople");
        unsafe { CertOpenStore(CERT_STORE_PROV_SYSTEM_W, Default::default(), None, CERT_OPEN_STORE_FLAGS(how), Some(name.as_ptr().cast())) }.map(Store)
    }

    fn has_ours(&self) -> bool {
        unsafe {
            let ours = CertCreateCertificateContext(X509_ASN_ENCODING, ours().certificate);
            if ours.is_null() {
                return false;
            }
            let found = CertFindCertificateInStore(self.0, X509_ASN_ENCODING | PKCS_7_ASN_ENCODING, 0, CERT_FIND_EXISTING, Some(ours.cast_const().cast()), None);
            let _ = CertFreeCertificateContext(Some(ours));
            let there = !found.is_null();
            if there {
                let _ = CertFreeCertificateContext(Some(found));
            }
            there
        }
    }

    fn has_named(&self, subject: PCWSTR) -> bool {
        unsafe {
            let found = CertFindCertificateInStore(self.0, X509_ASN_ENCODING | PKCS_7_ASN_ENCODING, 0, CERT_FIND_SUBJECT_STR_W, Some(subject.as_ptr().cast()), None);
            let there = !found.is_null();
            if there {
                let _ = CertFreeCertificateContext(Some(found));
            }
            there
        }
    }

    fn clear(&self) -> Result<()> {
        self.clear_named(SUBJECT)?;
        self.clear_named(before::SUBJECT)
    }

    fn clear_named(&self, subject: PCWSTR) -> Result<()> {
        unsafe {
            let ours = CertCreateCertificateContext(X509_ASN_ENCODING, ours().certificate);
            if ours.is_null() {
                return Err(Error::from_thread());
            }
            let mut last: Option<*const CERT_CONTEXT> = None;
            let out = loop {
                let found = CertFindCertificateInStore(self.0, X509_ASN_ENCODING | PKCS_7_ASN_ENCODING, 0, CERT_FIND_SUBJECT_STR_W, Some(subject.as_ptr().cast()), last);
                if found.is_null() {
                    break Ok(());
                }
                if CertCompareCertificateName(X509_ASN_ENCODING, &(*(*found).pCertInfo).Subject, &(*(*ours).pCertInfo).Subject).as_bool() {
                    if let Err(e) = CertDeleteCertificateFromStore(CertDuplicateCertificateContext(Some(found))) {
                        let _ = CertFreeCertificateContext(Some(found));
                        break Err(e);
                    }
                }
                last = Some(found);
            };
            let _ = CertFreeCertificateContext(Some(ours));
            out
        }
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = unsafe { CertCloseStore(Some(self.0), 0) };
    }
}

pub fn trusted() -> bool {
    Store::open(false).is_ok_and(|s| s.has_ours())
}

fn old_trusted() -> bool {
    Store::open(false).is_ok_and(|s| s.has_named(before::SUBJECT))
}

pub fn trust(on: bool) -> Result<()> {
    let s = Store::open(true)?;
    s.clear()?;
    if on { unsafe { CertAddEncodedCertificateToStore(Some(s.0), X509_ASN_ENCODING, ours().certificate, CERT_STORE_ADD_REPLACE_EXISTING, None) } } else { Ok(()) }
}

pub fn as_admin(arg: &str) -> Outcome {
    match start_as_admin(arg, || ()) {
        Ok(0) => Outcome::Done,
        Ok(_) => Outcome::Failed(crate::i18n::tr("Windows didn't take the certificate").into()),
        Err(why) => why,
    }
}

pub fn start_as_admin(arg: &str, mut meanwhile: impl FnMut()) -> std::result::Result<u32, Outcome> {
    let Ok(exe) = std::env::current_exe() else { return Err(Outcome::Failed("no path".into())) };
    let (file, args) = (HSTRING::from(exe.as_path()), HSTRING::from(arg));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        ..Default::default()
    };
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut info) {
            return Err(if e.code() == ERROR_CANCELLED.to_hresult() { Outcome::Declined } else { Outcome::Failed(e.message().to_string()) });
        }
        while WaitForSingleObject(info.hProcess, 300) == WAIT_TIMEOUT {
            meanwhile();
        }
        let mut code = 1;
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        Ok(code)
    }
}

fn registered() -> Vec<Package> {
    named(NAME, PUBLISHER)
}

fn old_registered() -> Vec<Package> {
    named(before::PACKAGE, before::PUBLISHER)
}

fn named(name: &str, publisher: &str) -> Vec<Package> {
    let all = PackageManager::new().and_then(|m| m.FindPackagesByUserSecurityIdNamePublisher(&HSTRING::new(), &name.into(), &publisher.into()));
    all.map(|v| v.into_iter().collect()).unwrap_or_default()
}

fn remove_all(packages: Vec<Package>) {
    for p in packages {
        let gone = p.Id().and_then(|i| i.FullName()).and_then(|n| PackageManager::new()?.RemovePackageAsync(&n)?.join());
        if let Err(e) = gone {
            log::debug(&format!("identity: {e}"));
        }
    }
}

pub fn forget_old() {
    remove_all(old_registered());
}

fn is_current(p: &Package, dir: &Path) -> bool {
    let version = p.Id().and_then(|i| i.Version()).map(|v| (v.Major, v.Minor, v.Build, v.Revision));
    let at = p.EffectiveExternalPath().map(|s| s.to_string_lossy());
    version.is_ok_and(|v| v == VERSION) && at.is_ok_and(|a| same_folder(&a, &dir.to_string_lossy()))
}

fn same_folder(a: &str, b: &str) -> bool {
    let plain = |s: &str| s.trim_end_matches('\\').to_lowercase();
    plain(a) == plain(b)
}

fn add(dir: &Path) -> Result<()> {
    forget_old();
    for p in registered() {
        PackageManager::new()?.RemovePackageAsync(&p.Id()?.FullName()?)?.join()?;
    }
    let (file, held) = super::install::stage_temp("Adareva.msix", ours().package).map_err(|e| Error::new(HRESULT(-1), e.to_string()))?;
    let uri = |p: &Path| Uri::CreateUri(&HSTRING::from(crate::tools::libre::address(p)));
    let done = (|| {
        let how = AddPackageOptions::new()?;
        how.SetExternalLocationUri(&uri(dir)?)?;
        let r = PackageManager::new()?.AddPackageByUriAsync(&uri(&file)?, &how)?.join()?;
        if r.IsRegistered()? { Ok(()) } else { Err(Error::new(r.ExtendedErrorCode()?, r.ErrorText()?.to_string_lossy())) }
    })();
    drop(held);
    if let Some(d) = file.parent() {
        let _ = std::fs::remove_dir_all(d);
    }
    done
}

pub fn register(dir: &Path, ask: bool) -> Outcome {
    if crate::store::STORE || registered().iter().any(|p| is_current(p, dir)) {
        return Outcome::Done;
    }
    give(dir, ask)
}

pub fn set_up(exe: &Path) -> Outcome {
    if crate::store::STORE {
        return Outcome::Done;
    }
    let dir = exe.parent().unwrap_or(exe);
    match super::install::become_app(exe) {
        Ok(true) => register(dir, true),
        Ok(false) => give(dir, true),
        Err(e) => Outcome::Failed(e),
    }
}

fn give(dir: &Path, ask: bool) -> Outcome {
    if !trusted() {
        match ask.then(|| as_admin(super::TRUST)) {
            Some(Outcome::Done) => {}
            Some(other) => return other,
            None => return Outcome::Declined,
        }
    }
    match add(dir) {
        Ok(()) => Outcome::Done,
        Err(e) => {
            log::debug(&format!("identity: {e}"));
            Outcome::Failed(e.message().to_string())
        }
    }
}

pub fn refresh(dir: &Path) {
    if !registered().is_empty() {
        register(dir, false);
    }
}

pub fn unregister() {
    remove_all(registered());
    forget_old();
    if trusted() || old_trusted() || crate::sensors::arrange::has_task() {
        as_admin(super::UNTRUST);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_package_is_the_one_in_the_manifest() {
        let m = include_str!("../../package/content/AppxManifest.xml");
        let (a, b, c, d) = VERSION;
        assert!(m.contains(&format!("Name=\"{NAME}\" Publisher=\"{PUBLISHER}\" Version=\"{a}.{b}.{c}.{d}\"")));
        let exe = belonging(include_bytes!("../../res/app.manifest"), true).unwrap();
        assert!(String::from_utf8(exe).unwrap().contains(&format!("publisher=\"{PUBLISHER}\" packageName=\"{NAME}\"")));
        assert!(PUBLISHER.ends_with(&unsafe { SUBJECT.to_string() }.unwrap()));
    }

    #[test]
    fn a_program_changes_sides_and_back() {
        let setup = include_bytes!("../../res/app.manifest");
        let app = belonging(setup, true).unwrap();
        assert_ne!(app, setup);
        assert_eq!(belonging(&app, true).unwrap(), app);
        assert_eq!(belonging(&app, false).unwrap(), setup);
        assert!(belonging(b"something else", true).is_err());
        assert!(belonging(&[&app[..], &app[..]].concat(), true).is_err());
    }

    #[test]
    fn folders_are_the_same_whatever_their_case() {
        assert!(same_folder(r"C:\A\Adareva\", r"c:\a\adareva"));
        assert!(!same_folder(r"C:\A\Adareva", r"C:\A"));
    }
}
