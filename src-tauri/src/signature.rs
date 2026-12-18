//! Check the primary Authenticode signer on a pinned vendor executable.
use std::{fs::File, os::windows::io::AsRawHandle, path::Path};
use windows_sys::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE},
    Security::{
        Cryptography::{szOID_COMMON_NAME, CertGetNameStringW, CERT_NAME_ATTR_TYPE},
        WinTrust::*,
    },
};

#[derive(Clone, Copy)]
pub(super) enum Vendor {
    Logitech,
    Blizzard,
}

impl Vendor {
    // Inspect the primary code signer returned by the same verification, not
    // the timestamp authority, a certificate elsewhere in the file or a label.
    pub(super) fn signer_matches(self, name: &[u16], count: usize) -> bool {
        let expected = match self {
            Self::Logitech => "Logitech Inc",
            Self::Blizzard => "Blizzard Entertainment, Inc.",
        };
        count == expected.len() + 1
            && name
                .get(..count)
                .is_some_and(|s| s.iter().copied().eq(expected.encode_utf16().chain([0])))
    }

    fn verified_signer(self, state: HANDLE) -> bool {
        if state.is_null() {
            return false;
        }
        // SAFETY: WinVerifyTrust owns these pointers until WTD_STATEACTION_CLOSE.
        // Check each pointer before dereferencing or passing it to the next API.
        unsafe {
            let provider = WTHelperProvDataFromStateData(state);
            if provider.is_null() {
                return false;
            }
            let signer = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);
            if signer.is_null() || (*signer).dwError != 0 {
                return false;
            }
            let Some(leaf) = WTHelperGetProvCertFromChain(signer, 0).as_ref() else {
                return false;
            };
            if leaf.pCert.is_null()
                || leaf.fSelfSigned != 0
                || leaf.fTestCert != 0
                || leaf.dwError != 0
            {
                return false;
            }
            let mut name = [0u16; 128];
            let n = CertGetNameStringW(
                leaf.pCert,
                CERT_NAME_ATTR_TYPE,
                0,
                szOID_COMMON_NAME.cast(),
                name.as_mut_ptr(),
                name.len() as u32,
            ) as usize;
            self.signer_matches(&name, n)
        }
    }

    pub(super) fn verified(self, path: &Path, file: &File) -> bool {
        let wide = super::wide(path.as_os_str());
        let mut info = WINTRUST_FILE_INFO {
            cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: wide.as_ptr(),
            hFile: file.as_raw_handle(),
            ..Default::default()
        };
        let mut data = WINTRUST_DATA {
            cbStruct: size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            dwUnionChoice: WTD_CHOICE_FILE,
            Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
            dwStateAction: WTD_STATEACTION_VERIFY,
            dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_DISABLE_MD2_MD4,
            ..Default::default()
        };
        let mut policy = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        // SAFETY: the UTF-16 path, pinned file and both structures outlive both
        // calls. WinVerifyTrust succeeds only on zero. Always release its state.
        unsafe {
            let ptr = std::ptr::from_mut(&mut data).cast();
            let valid = WinVerifyTrust(INVALID_HANDLE_VALUE, &mut policy, ptr) == 0
                && self.verified_signer(data.hWVTStateData);
            data.dwStateAction = WTD_STATEACTION_CLOSE;
            WinVerifyTrust(
                INVALID_HANDLE_VALUE,
                &mut policy,
                std::ptr::from_mut(&mut data).cast(),
            );
            valid
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blizzard_signer_is_exact_and_never_accepted_for_logitech() {
        let valid = super::super::wide(std::ffi::OsStr::new("Blizzard Entertainment, Inc."));
        assert!(Vendor::Blizzard.signer_matches(&valid, valid.len()));
        assert!(!Vendor::Logitech.signer_matches(&valid, valid.len()));
        assert!(!Vendor::Blizzard.signer_matches(&valid, valid.len() - 1));
        assert!(!Vendor::Blizzard.signer_matches(&valid[..2], valid.len()));
        for bad in [
            "Blizzard Entertainment",
            "Blizzard Entertainment, Inc",
            "Blizzard Entertainment, Inc.\0other",
            "Other Blizzard Entertainment, Inc.",
            "blizzard entertainment, inc.",
            "Logitech Inc",
        ] {
            let name = super::super::wide(std::ffi::OsStr::new(bad));
            assert!(!Vendor::Blizzard.signer_matches(&name, name.len()));
        }
    }
}
