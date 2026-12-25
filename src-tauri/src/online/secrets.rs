//! Encrypts sign-in details with the Windows Data Protection API, so they can
//! only be read by the same Windows user on the same PC.

use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

use crate::error::{Error, Result};

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() }
}

/// Copies what Windows allocated, then hands the memory back.
fn take(output: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    // SAFETY: Windows filled in a valid pointer and length, and asks the caller
    // to release the memory with LocalFree.
    unsafe {
        let data = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        data
    }
}

pub fn encrypt(data: &[u8]) -> Result<Vec<u8>> {
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: the input outlives the call and Windows does not write to it.
    unsafe {
        CryptProtectData(
            &blob(data),
            PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    }
    .map_err(|e| Error::msg(format!("Windows could not protect the sign-in: {e}")))?;
    Ok(take(output))
}

pub fn decrypt(data: &[u8]) -> Result<Vec<u8>> {
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as above.
    unsafe {
        CryptUnprotectData(
            &blob(data),
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    }
    .map_err(|_| Error::msg("The saved sign-in can no longer be read. Please connect again."))?;
    Ok(take(output))
}

#[cfg(test)]
mod tests {
    #[test]
    fn round_trip_hides_the_content() {
        let secret = b"a token that must stay private";
        let sealed = super::encrypt(secret).unwrap();
        assert!(!sealed.windows(5).any(|w| w == b"token"));
        assert_eq!(super::decrypt(&sealed).unwrap(), secret);
        assert!(super::decrypt(b"garbage").is_err());
    }
}
