use std::{
    fs::{File, OpenOptions},
    mem::size_of,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
};
use windows_sys::Win32::Security::{Cryptography::*, WinTrust::*};

// Keep the file open without write/delete sharing until CreateProcess returns.
pub(super) struct Verified {
    pub path: PathBuf,
    _lock: File,
}

pub(super) fn verify(name: &str, path: &Path) -> Option<Verified> {
    let path = path.canonicalize().ok()?;
    let lock = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .ok()?;
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: wide.as_ptr(),
        hFile: lock.as_raw_handle(),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        ..Default::default()
    };
    // Read the actual verified leaf, never the executable's version metadata.
    let publisher = unsafe {
        let mut policy = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let status = WinVerifyTrustEx(std::ptr::null_mut(), &mut policy, &mut data);
        let org = if status == 0 && !data.hWVTStateData.is_null() {
            organization(&data)
        } else {
            None
        };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrustEx(std::ptr::null_mut(), &mut policy, &mut data);
        org
    }?;
    matches!(
        (name, publisher.as_str()),
        ("codex", "OpenAI OpCo, LLC" | "OpenAI, L.L.C.")
            | ("agy", "Google LLC")
            | ("claude", "Anthropic, PBC" | "Anthropic PBC")
    )
    .then_some(Verified { path, _lock: lock })
}

unsafe fn organization(data: &WINTRUST_DATA) -> Option<String> {
    let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
    if provider.is_null() {
        return None;
    }
    let signer = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);
    if signer.is_null() {
        return None;
    }
    let cert = WTHelperGetProvCertFromChain(signer, 0).as_ref()?.pCert;
    if cert.is_null() {
        return None;
    }
    let mut buf = [0u16; 256];
    let n = CertGetNameStringW(
        cert,
        CERT_NAME_ATTR_TYPE,
        0,
        szOID_ORGANIZATION_NAME.cast(),
        buf.as_mut_ptr(),
        buf.len() as u32,
    );
    if n <= 1 || n as usize >= buf.len() {
        return None;
    }
    String::from_utf16(&buf[..n as usize - 1]).ok()
}

#[test]
fn reject_unsigned_and_unrelated_publishers() {
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("codex.exe");
    std::fs::write(&fake, b"OpenAI OpCo, LLC").unwrap();
    assert!(verify("codex", &fake).is_none());
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/cmd.exe");
    assert!(verify("codex", &system).is_none());
}

#[test]
#[ignore = "requires local signed Codex and Antigravity"]
fn local_publishers() {
    for name in ["codex", "agy"] {
        let cli = super::find(name).ok().expect(name);
        assert!(verify("claude", &cli.path).is_none());
        assert!(super::hidden(&cli.path)
            .arg("--version")
            .output()
            .unwrap()
            .status
            .success());
    }
}
