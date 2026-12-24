//! The only saved display value is one enum. Never write Windows' own theme.
use crate::appearance::Appearance;
#[cfg(not(feature = "store"))]
use winreg::enums::KEY_SET_VALUE;
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE},
};

#[cfg(not(feature = "store"))]
const KEY: &str = r"Software\SentinelMaintenance";
const NAME: &str = "AppearanceV1";

pub fn system_dark() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            KEY_QUERY_VALUE,
        )
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .is_ok_and(|value| value == 0)
}

#[cfg(not(feature = "store"))]
pub fn load() -> Appearance {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(KEY, KEY_QUERY_VALUE)
        .and_then(|key| key.get_value::<u32, _>(NAME))
        .map(Appearance::from_code)
        .unwrap_or_default()
}

#[cfg(not(feature = "store"))]
pub fn save(value: Appearance) -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags(KEY, KEY_SET_VALUE)
        .and_then(|(key, _)| key.set_value(NAME, &value.code()))
        .is_ok()
}

// Use the MSIX package's own sandboxed application settings. No registry
// preferences shared with the full desktop edition, even on the same account.
#[cfg(feature = "store")]
fn settings(value: Option<Appearance>) -> windows::core::Result<Appearance> {
    use windows::{
        Foundation::{IPropertyValue, PropertyValue},
        Storage::ApplicationData,
        core::{HSTRING, Interface},
    };
    let key = HSTRING::from(NAME);
    let values = ApplicationData::Current()?.LocalSettings()?.Values()?;
    if let Some(mode) = value {
        values.Insert(&key, &PropertyValue::CreateUInt32(mode.code())?)?;
    }
    let stored = values.Lookup(&key)?.cast::<IPropertyValue>()?.GetUInt32()?;
    Ok(Appearance::from_code(stored))
}

#[cfg(feature = "store")]
pub fn load() -> Appearance {
    settings(None).unwrap_or_default()
}

#[cfg(feature = "store")]
pub fn save(value: Appearance) -> bool {
    settings(Some(value)).is_ok_and(|saved| value == saved)
}
