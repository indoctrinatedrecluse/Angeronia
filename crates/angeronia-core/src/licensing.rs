use crate::logging::log_event;
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const LICENSOR_BASE_URL: &str = "https://licensor-h5zdysrkqa-uc.a.run.app";
pub const PRODUCT_ID: &str = "angeronia";
pub const TRIAL_DAYS: u64 = 60;
pub const LICENSE_TEXT: &str = include_str!("../../../LICENSE");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LicenseTier {
    Trial,
    User,
    Dev,
    Admin,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StoredLicenseVault {
    pub trial_started_at: u64,
    pub license_key_enc: Option<String>,
    pub tier: Option<String>,
    pub username: Option<String>,
    pub status: Option<String>,
    pub expires_at: Option<String>,
    pub grace_days_left: Option<i64>,
    pub last_validated_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LicenseView {
    pub tier: LicenseTier,
    pub is_paid: bool,
    pub locked: bool,
    pub lock_reason: Option<String>,
    pub status: String,
    pub masked_key: String,
    pub has_stored_key: bool,
    pub username: String,
    pub hwid: String,
    pub trial_days_left: u64,
    pub expires_at: Option<String>,
    pub message: String,
    pub license_text: String,
}

#[derive(Debug, Deserialize)]
struct ActivateResponse {
    success: Option<bool>,
    status: Option<String>,
    message: Option<String>,
    expires_at: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ValidateResponse {
    valid: bool,
    status: Option<String>,
    prefix: Option<String>,
    username: Option<String>,
    expires_at: Option<String>,
    message: Option<String>,
    grace_days_left: Option<i64>,
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Computes a deterministic Hardware ID (HWID) for node-locking via Licensor.
pub fn compute_hwid() -> String {
    let machine_guid = read_machine_guid().unwrap_or_default();
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "unknown-host".to_string());
    let raw = format!(
        "{machine_guid}-{host}-{}-{}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().take(10).map(|b| format!("{b:02X}")).collect();
    format!("ANG-{hex}")
}

#[cfg(target_os = "windows")]
fn read_machine_guid() -> Option<String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let crypto = hklm.open_subkey("SOFTWARE\\Microsoft\\Cryptography").ok()?;
    crypto.get_value::<String, _>("MachineGuid").ok()
}

#[cfg(target_os = "macos")]
fn read_machine_guid() -> Option<String> {
    let out = std::process::Command::new("ioreg")
        .args(["-rd1", "-c", "IOPlatformExpertDevice"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if line.contains("IOPlatformUUID") {
            return line.split('"').nth(3).map(str::to_string);
        }
    }
    None
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn read_machine_guid() -> Option<String> {
    std::fs::read_to_string("/etc/machine-id")
        .ok()
        .map(|s| s.trim().to_string())
}

#[cfg(target_os = "windows")]
fn dpapi_protect(plaintext: &str) -> Result<String, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };

    let bytes = plaintext.as_bytes();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        return Err("Win32 CryptProtectData failed".to_string());
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let encoded = B64.encode(slice);
    unsafe {
        LocalFree(out_blob.pbData as *mut _);
    }
    Ok(encoded)
}

#[cfg(target_os = "windows")]
fn dpapi_unprotect(encoded: &str) -> Result<String, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };

    let raw = B64
        .decode(encoded.trim())
        .map_err(|e| format!("Invalid base64 license blob: {e}"))?;
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: raw.len() as u32,
        pbData: raw.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        return Err("Win32 CryptUnprotectData failed".to_string());
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let plain = String::from_utf8_lossy(slice).to_string();
    unsafe {
        LocalFree(out_blob.pbData as *mut _);
    }
    Ok(plain)
}

#[cfg(not(target_os = "windows"))]
fn dpapi_protect(plaintext: &str) -> Result<String, String> {
    if let Ok(entry) = keyring::Entry::new("angeronia-ide", "license-key")
        && entry.set_password(plaintext).is_ok()
    {
        return Ok("KEYRING".to_string());
    }
    let key = Sha256::digest(compute_hwid().as_bytes());
    let xored: Vec<u8> = plaintext
        .as_bytes()
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ key[i % key.len()])
        .collect();
    Ok(format!("ANGK1:{}", B64.encode(&xored)))
}

#[cfg(not(target_os = "windows"))]
fn dpapi_unprotect(encoded: &str) -> Result<String, String> {
    let trimmed = encoded.trim();
    if trimmed == "KEYRING" {
        let entry = keyring::Entry::new("angeronia-ide", "license-key")
            .map_err(|e| format!("Keyring error: {e}"))?;
        return entry
            .get_password()
            .map_err(|e| format!("Failed to read license from OS keyring: {e}"));
    }
    let b64 = trimmed.strip_prefix("ANGK1:").unwrap_or(trimmed);
    let raw = B64
        .decode(b64)
        .map_err(|e| format!("Invalid license blob: {e}"))?;
    if trimmed.starts_with("ANGK1:") {
        let key = Sha256::digest(compute_hwid().as_bytes());
        let plain: Vec<u8> = raw
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ key[i % key.len()])
            .collect();
        return Ok(String::from_utf8_lossy(&plain).to_string());
    }
    Ok(String::from_utf8_lossy(&raw).to_string())
}

#[cfg(target_os = "windows")]
fn load_vault() -> StoredLicenseVault {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut vault = if let Ok(key) = hkcu.open_subkey("Software\\Angeronia\\License") {
        let json_str: String = key.get_value("VaultJson").unwrap_or_default();
        serde_json::from_str::<StoredLicenseVault>(&json_str).unwrap_or_default()
    } else {
        StoredLicenseVault::default()
    };

    if vault.trial_started_at == 0 {
        vault.trial_started_at = now_epoch();
        let _ = save_vault(&vault);
    }
    vault
}

#[cfg(target_os = "windows")]
fn save_vault(vault: &StoredLicenseVault) -> Result<(), String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey("Software\\Angeronia\\License")
        .map_err(|e| format!("Failed to open HKCU registry key: {e}"))?;
    let json_str =
        serde_json::to_string(vault).map_err(|e| format!("Failed to serialize vault: {e}"))?;
    key.set_value("VaultJson", &json_str)
        .map_err(|e| format!("Failed to write registry VaultJson: {e}"))?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn non_windows_vault_path() -> std::path::PathBuf {
    let base = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(".config").join("angeronia").join("license.json")
}

#[cfg(not(target_os = "windows"))]
fn load_vault() -> StoredLicenseVault {
    let p = non_windows_vault_path();
    let mut vault = std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<StoredLicenseVault>(&s).ok())
        .unwrap_or_default();
    if vault.trial_started_at == 0 {
        vault.trial_started_at = now_epoch();
        let _ = save_vault(&vault);
    }
    vault
}

#[cfg(not(target_os = "windows"))]
fn save_vault(vault: &StoredLicenseVault) -> Result<(), String> {
    let p = non_windows_vault_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json_str = serde_json::to_string(vault).map_err(|e| e.to_string())?;
    std::fs::write(&p, json_str).map_err(|e| e.to_string())
}

pub fn parse_tier_from_key(key: &str) -> Result<LicenseTier, String> {
    let upper = key.trim().to_ascii_uppercase();
    if upper.starts_with("ADM-") {
        Ok(LicenseTier::Admin)
    } else if upper.starts_with("DEV-") {
        Ok(LicenseTier::Dev)
    } else if upper.starts_with("USER-") {
        Ok(LicenseTier::User)
    } else {
        Err(
            "License key must start with ADM-, DEV-, or USER- (e.g. USER-XXXX-XXXX-XXXX)."
                .to_string(),
        )
    }
}

pub fn mask_license_key(key: &str) -> String {
    let parts: Vec<&str> = key.trim().split('-').collect();
    if parts.len() >= 4 {
        format!("{}-****-****-{}", parts[0], parts[parts.len() - 1])
    } else if key.len() > 8 {
        format!("{}****{}", &key[..4], &key[key.len() - 4..])
    } else {
        "****".to_string()
    }
}

fn build_view(vault: &StoredLicenseVault, message_override: Option<String>) -> LicenseView {
    let hwid = compute_hwid();
    let elapsed = now_epoch().saturating_sub(vault.trial_started_at);
    let trial_total_secs = TRIAL_DAYS * 86_400;
    let trial_days_left = if elapsed >= trial_total_secs {
        0
    } else {
        (trial_total_secs - elapsed).div_ceil(86_400)
    };

    if let Some(ref enc) = vault.license_key_enc
        && let Ok(plain) = dpapi_unprotect(enc)
    {
        let tier = match vault.tier.as_deref() {
            Some("admin") => LicenseTier::Admin,
            Some("dev") => LicenseTier::Dev,
            Some("user") => LicenseTier::User,
            _ => parse_tier_from_key(&plain).unwrap_or(LicenseTier::User),
        };
        let status = vault.status.clone().unwrap_or_else(|| "active".to_string());
        let invalid_status = matches!(
            status.as_str(),
            "expired" | "revoked" | "suspended" | "not_found" | "unassigned" | "hwid_unregistered"
        );
        let locked = invalid_status;
        let lock_reason = if locked {
            Some(format!(
                "Paid license is {status}. Please activate a valid license to unlock Angeronia."
            ))
        } else {
            None
        };
        return LicenseView {
            tier,
            is_paid: !locked,
            locked,
            lock_reason,
            status: status.clone(),
            masked_key: mask_license_key(&plain),
            has_stored_key: true,
            username: vault.username.clone().unwrap_or_default(),
            hwid,
            trial_days_left,
            expires_at: vault.expires_at.clone(),
            message: message_override.unwrap_or_else(|| {
                if locked {
                    format!("License status: {status}")
                } else {
                    "Licensed & active".to_string()
                }
            }),
            license_text: LICENSE_TEXT.to_string(),
        };
    }

    let locked = trial_days_left == 0;
    let lock_reason = if locked {
        Some(
            "Your 60-day evaluation trial has expired. Enter a valid USER, DEV, or ADM license to continue."
                .to_string(),
        )
    } else {
        None
    };

    LicenseView {
        tier: LicenseTier::Trial,
        is_paid: false,
        locked,
        lock_reason,
        status: if locked { "expired" } else { "trial" }.to_string(),
        masked_key: format!("TRIAL-{trial_days_left}D-LEFT"),
        has_stored_key: false,
        username: "Evaluation User".to_string(),
        hwid,
        trial_days_left,
        expires_at: None,
        message: message_override.unwrap_or_else(|| {
            if locked {
                "60-day Trial expired".to_string()
            } else {
                format!("60-day Evaluation Trial ({trial_days_left} days remaining)")
            }
        }),
        license_text: LICENSE_TEXT.to_string(),
    }
}

/// Returns the current license view from the persistent Windows Registry vault.
pub fn get_license_state() -> LicenseView {
    let vault = load_vault();
    build_view(&vault, None)
}

/// Decrypts the stored paid license key on-demand for the Reveal button.
pub fn reveal_license_key() -> Result<String, String> {
    let vault = load_vault();
    let enc = vault
        .license_key_enc
        .ok_or_else(|| "No paid license key is currently stored.".to_string())?;
    dpapi_unprotect(&enc)
}

/// Activates a paid license (`ADM-`, `DEV-`, `USER-`) against Licensor, recording HWID and persisting encrypted state.
pub async fn activate_license(
    license_key: &str,
    username: &str,
    password: &str,
) -> Result<LicenseView, String> {
    let key = license_key.trim().to_ascii_uppercase();
    let user = username.trim();
    let tier = parse_tier_from_key(&key)?;

    if user.is_empty() {
        return Err("Username is required to activate a license.".to_string());
    }
    if tier != LicenseTier::Admin && password.trim().is_empty() {
        return Err(
            "Password is required for USER and DEV licenses (ADM licenses do not require a password)."
                .to_string(),
        );
    }

    let hwid = compute_hwid();
    let machine_name = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Angeronia-Workstation".to_string());
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);

    let payload = serde_json::json!({
        "license_key": key,
        "product_id": PRODUCT_ID,
        "username": user,
        "password": if tier == LicenseTier::Admin && password.trim().is_empty() { "" } else { password },
        "hwid": hwid,
        "machine_name": machine_name,
        "platform": platform,
        "app_version": env!("CARGO_PKG_VERSION"),
    });

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .post(format!("{LICENSOR_BASE_URL}/api/v1/license/activate"))
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("Failed to reach Licensor server: {e}"))?;

    let status_code = resp.status();
    let body_text = resp.text().await.unwrap_or_default();
    let parsed: ActivateResponse = serde_json::from_str(&body_text).unwrap_or(ActivateResponse {
        success: None,
        status: None,
        message: None,
        expires_at: None,
        error: Some(body_text.clone()),
    });

    if !status_code.is_success() || parsed.success == Some(false) {
        let err_msg = parsed
            .error
            .or(parsed.message)
            .unwrap_or_else(|| format!("Activation rejected ({status_code})"));
        return Err(err_msg);
    }

    let mut vault = load_vault();
    vault.license_key_enc = Some(dpapi_protect(&key)?);
    vault.tier = Some(match tier {
        LicenseTier::Admin => "admin".to_string(),
        LicenseTier::Dev => "dev".to_string(),
        LicenseTier::User => "user".to_string(),
        LicenseTier::Trial => "trial".to_string(),
    });
    vault.username = Some(user.to_string());
    vault.status = Some(parsed.status.unwrap_or_else(|| "active".to_string()));
    vault.expires_at = parsed.expires_at;
    vault.last_validated_at = Some(now_epoch());
    save_vault(&vault)?;

    log_event(
        "INFO",
        "licensing",
        &format!("Activated {:?} license for user '{user}'", tier),
    );

    Ok(build_view(
        &vault,
        Some(
            parsed
                .message
                .unwrap_or_else(|| "License activated!".to_string()),
        ),
    ))
}

/// Validates the currently stored paid license against Licensor (`/api/v1/license/validate`).
pub async fn validate_license_heartbeat() -> LicenseView {
    let mut vault = load_vault();
    let Some(ref enc) = vault.license_key_enc else {
        return build_view(&vault, None);
    };
    let Ok(key) = dpapi_unprotect(enc) else {
        return build_view(
            &vault,
            Some("Stored license could not be decrypted.".to_string()),
        );
    };

    let hwid = compute_hwid();
    let username = vault.username.clone().unwrap_or_default();
    let payload = serde_json::json!({
        "license_key": key,
        "product_id": PRODUCT_ID,
        "hwid": hwid,
        "username": username,
    });

    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    else {
        return build_view(&vault, None);
    };

    match client
        .post(format!("{LICENSOR_BASE_URL}/api/v1/license/validate"))
        .json(&payload)
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(val) = resp.json::<ValidateResponse>().await {
                vault.status =
                    Some(val.status.unwrap_or_else(|| {
                        if val.valid { "active" } else { "expired" }.to_string()
                    }));
                if let Some(u) = val.username.filter(|s| !s.is_empty()) {
                    vault.username = Some(u);
                }
                if let Some(p) = val.prefix.as_deref() {
                    vault.tier = Some(match p {
                        "ADM" => "admin".to_string(),
                        "DEV" => "dev".to_string(),
                        _ => "user".to_string(),
                    });
                }
                vault.expires_at = val.expires_at;
                vault.grace_days_left = val.grace_days_left;
                vault.last_validated_at = Some(now_epoch());
                let _ = save_vault(&vault);
                return build_view(&vault, val.message);
            }
        }
        Ok(_) | Err(_) => {
            // Offline grace: keep cached state when server is unreachable
        }
    }

    build_view(&vault, None)
}

/// Removes the stored paid license (optionally deactivating on Licensor) and reverts cleanly to Trial mode.
pub async fn remove_license(password: Option<&str>) -> Result<LicenseView, String> {
    let mut vault = load_vault();
    if let Some(ref enc) = vault.license_key_enc
        && let Ok(key) = dpapi_unprotect(enc)
    {
        let hwid = compute_hwid();
        let username = vault.username.clone().unwrap_or_default();
        if let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .build()
        {
            let _ = client
                .post(format!("{LICENSOR_BASE_URL}/api/v1/license/deactivate"))
                .json(&serde_json::json!({
                    "license_key": key,
                    "product_id": PRODUCT_ID,
                    "hwid": hwid,
                    "username": username,
                    "password": password.unwrap_or(""),
                }))
                .send()
                .await;
        }
    }

    vault.license_key_enc = None;
    vault.tier = None;
    vault.username = None;
    vault.status = None;
    vault.expires_at = None;
    vault.grace_days_left = None;
    vault.last_validated_at = None;
    save_vault(&vault)?;

    log_event(
        "INFO",
        "licensing",
        "Removed paid license; reverted to Trial.",
    );
    Ok(build_view(
        &vault,
        Some("Paid license removed. Reverted to 60-day Evaluation Trial.".to_string()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tiers_and_masks_keys() {
        assert_eq!(
            parse_tier_from_key("ADM-1111-2222-3333").unwrap(),
            LicenseTier::Admin
        );
        assert_eq!(
            parse_tier_from_key("DEV-1111-2222-3333").unwrap(),
            LicenseTier::Dev
        );
        assert_eq!(
            parse_tier_from_key("USER-1111-2222-3333").unwrap(),
            LicenseTier::User
        );
        assert!(parse_tier_from_key("BAD-1111").is_err());
        assert_eq!(
            mask_license_key("USER-AAAA-BBBB-CCCC"),
            "USER-****-****-CCCC"
        );
    }

    #[test]
    fn dpapi_roundtrip_works() {
        let secret = "DEV-ABCD-1234-WXYZ";
        let enc = dpapi_protect(secret).unwrap();
        assert_ne!(enc, secret);
        let dec = dpapi_unprotect(&enc).unwrap();
        assert_eq!(dec, secret);
    }

    #[test]
    fn computes_stable_hwid() {
        let h1 = compute_hwid();
        let h2 = compute_hwid();
        assert_eq!(h1, h2);
        assert!(h1.starts_with("ANG-"));
    }
}
