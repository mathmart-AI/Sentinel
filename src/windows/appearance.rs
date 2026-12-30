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

/// Read on focus and after a profile change, never on a frame timer. These
/// queries are independent of the saved preference and never change Windows.
pub fn effects() -> crate::appearance::Effects {
    use crate::appearance::{Contrast, Effects};
    use windows::Win32::{
        Graphics::Gdi::{
            COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor,
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{
                SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SystemParametersInfoW,
            },
        },
    };
    let mut hc = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let mut motion = windows::core::BOOL(0);
    // SAFETY: both SPI_GET calls receive their documented writable output
    // types and sizes. Windows owns any scheme name; we never dereference it.
    let (known, animations) = unsafe {
        (
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                hc.cbSize,
                Some(std::ptr::addr_of_mut!(hc).cast()),
                Default::default(),
            )
            .is_ok(),
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some(std::ptr::addr_of_mut!(motion).cast()),
                Default::default(),
            )
            .is_ok(),
        )
    };
    let contrast = (known && hc.dwFlags.contains(HCF_HIGHCONTRASTON)).then(|| {
        let color = |index| {
            // SAFETY: these are the predefined system colour indices.
            let [r, g, b, _] = unsafe { GetSysColor(index) }.to_le_bytes();
            iced::Color::from_rgb8(r, g, b)
        };
        Contrast {
            background: color(COLOR_WINDOW),
            text: color(COLOR_WINDOWTEXT),
            selection: color(COLOR_HIGHLIGHT),
            selected_text: color(COLOR_HIGHLIGHTTEXT),
        }
    });
    let transparency = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            KEY_QUERY_VALUE,
        )
        .and_then(|key| key.get_value::<u32, _>("EnableTransparency"))
        .is_ok_and(|v| v != 0);
    Effects {
        transparency: known && transparency,
        motion: known && animations && motion.as_bool(),
        contrast,
    }
}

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

// Only the disposable release VM calls this test, between the 6.5 upgrade
// and a second real launch. The workflow owns and removes its fixture.
#[cfg(all(test, not(feature = "store")))]
#[test]
#[ignore = "Disposable Windows CI preference fixture required"]
fn live_theme_upgrade() {
    for (name, expected) in [
        ("GITHUB_ACTIONS", "true"),
        ("RUNNER_ENVIRONMENT", "github-hosted"),
        ("SENTINEL_THEME_FIXTURE", "upgrade-from-6.5.0"),
    ] {
        assert_eq!(std::env::var(name).as_deref(), Ok(expected));
    }
    let previous = load();
    assert_eq!(previous, Appearance::Dark);
    let system = system_dark();
    let options = effects();
    if options.contrast.is_none() {
        assert!(previous.dark(system));
    }
    assert!(save(Appearance::Glass));
    assert_eq!(load(), Appearance::Glass);
    if !options.transparency || options.contrast.is_some() {
        assert!(!options.animate());
    }
    println!("Verified theme preference: Dark from 6.5, then Glass (code 3)");
}
