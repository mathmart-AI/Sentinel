//! Verify the embedded Authenticode signature with the OS trust policy, then
//! check the organization in the verified leaf. No network lookup is forced.
use super::err;
use ::windows::{
    Win32::{
        Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE},
        Security::{
            Cryptography::{CERT_NAME_ATTR_TYPE, CertGetNameStringW, szOID_ORGANIZATION_NAME},
            WinTrust::*,
        },
        Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ},
    },
    core::{HSTRING, PCWSTR},
};
use std::{
    fs::{File, OpenOptions},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};

fn organization(state: HANDLE) -> Option<String> {
    // SAFETY: this is called only after a successful WinVerifyTrust and
    // before CLOSE. All provider-owned data is copied before returning.
    unsafe {
        let data = WTHelperProvDataFromStateData(state);
        if data.is_null() {
            return None;
        }
        let signer = WTHelperGetProvSignerFromChain(data, 0, false, 0);
        if signer.is_null() {
            return None;
        }
        let leaf = WTHelperGetProvCertFromChain(signer, 0).as_ref()?;
        if leaf.pCert.is_null() || leaf.fTestCert.as_bool() || leaf.fSelfSigned.as_bool() {
            return None;
        }
        let mut buffer = [0; 512];
        let count = CertGetNameStringW(
            leaf.pCert,
            CERT_NAME_ATTR_TYPE,
            0,
            Some(szOID_ORGANIZATION_NAME.as_ptr().cast()),
            Some(&mut buffer),
        ) as usize;
        if count <= 1 || count >= buffer.len() {
            return None;
        }
        String::from_utf16(&buffer[..count - 1]).ok()
    }
}

// Hold a handle without FILE_SHARE_WRITE/DELETE until process creation.
pub(super) fn defender(path: &Path) -> Result<File, String> {
    microsoft(path, "MpCmdRun.exe")
}

pub(super) fn winget(path: &Path) -> Result<File, String> {
    microsoft(path, "winget.exe")
}

fn microsoft(path: &Path, expected: &str) -> Result<File, String> {
    if path.file_name() != Some(std::ffi::OsStr::new(expected)) {
        return Err("Nom d’exécutable inattendu.".into());
    }
    let (file, publisher) = signed_file(path)?;
    if publisher != "Microsoft Corporation" {
        return Err(format!("Signature Microsoft de {expected} non confirmée."));
    }
    Ok(file)
}

// Keep the verified file handle open through the registry transaction.
// The startup inventory never executes the file.
pub(super) fn signed_file(path: &Path) -> Result<(File, String), String> {
    checked(path, false)
}

pub(super) fn downloaded(path: &Path) -> Result<(File, String), String> {
    checked(path, true)
}

fn checked(path: &Path, online: bool) -> Result<(File, String), String> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .map_err(err)?;
    let meta = file.metadata().map_err(err)?;
    if !meta.is_file() || crate::cleanup::is_link(&meta) {
        return Err("Exécutable redirigé.".into());
    }
    let name = HSTRING::from(path.as_os_str());
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(name.as_ptr()),
        hFile: HANDLE(file.as_raw_handle()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: if online {
            WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT
        } else {
            WTD_CACHE_ONLY_URL_RETRIEVAL
        },
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let window = HWND(INVALID_HANDLE_VALUE.0);
    // SAFETY: info, name, file and data remain alive across both FFI calls.
    let code = unsafe { WinVerifyTrustEx(window, &mut action, &mut data) };
    let publisher = (code == 0)
        .then(|| organization(data.hWVTStateData))
        .flatten();
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    unsafe {
        WinVerifyTrustEx(window, &mut action, &mut data);
    }
    let publisher = publisher.ok_or_else(|| format!("Signature non confirmée (0x{code:08X})."))?;
    Ok((file, publisher))
}

#[test]
fn rejects_an_unsigned_substitute() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("MpCmdRun.exe");
    std::fs::write(&path, b"unsigned fixture").unwrap();
    assert!(defender(&path).is_err());
}
