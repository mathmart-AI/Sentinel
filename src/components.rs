//! Parse DISM /English output conservatively. Only submit the precise
//! preview to a second independent check; never infer savings from WinSxS size.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Store {
    pub packages: u32,
    pub recommended: bool,
}

fn field<'a>(output: &'a str, name: &str) -> Option<&'a str> {
    let mut found = output.lines().filter_map(|line| {
        let (key, value) = line.trim().split_once(':')?;
        key.trim()
            .eq_ignore_ascii_case(name)
            .then_some(value.trim())
    });
    let value = found.next()?;
    found.next().is_none().then_some(value)
}

impl Store {
    pub fn parse(output: &str) -> Option<Self> {
        let packages = field(output, "Number of Reclaimable Packages")?
            .parse()
            .ok()?;
        let recommended = match field(output, "Component Store Cleanup Recommended")?
            .to_ascii_lowercase()
            .as_str()
        {
            "yes" => true,
            "no" => false,
            _ => return None,
        };
        Some(Self {
            packages,
            recommended,
        })
    }
    pub fn can_clean(self) -> bool {
        self.packages > 0 && self.recommended
    }
    pub fn verify(self, current: Self) -> Result<(), String> {
        if self == current && current.can_clean() {
            Ok(())
        } else {
            Err("État différent de l’aperçu ou nettoyage non recommandé. Relancez l’analyse des composants.".into())
        }
    }
    pub fn describe(self) -> String {
        format!(
            "Paquets remplacés récupérables · {}. Nettoyage recommandé par DISM : {}. Ce nombre n’est pas une estimation d’espace libre.",
            self.packages,
            if self.recommended { "oui" } else { "non" }
        )
    }
}

#[test]
fn only_an_explicit_stable_dism_recommendation_is_eligible() {
    let output = "Actual Size of Component Store : 6.4 GB\r\n  Number of Reclaimable Packages : 3 \r\n Component Store Cleanup Recommended : Yes\r\n";
    let store = Store::parse(output).unwrap();
    assert!(store.can_clean());
    assert!(store.verify(store).is_ok());
    for stale in [
        output.replace("3", "0"),
        output.replace("Yes", "No"),
        output.replace("3", "5"),
    ] {
        assert!(store.verify(Store::parse(&stale).unwrap()).is_err());
    }
    for bad in [
        String::new(),
        output.repeat(2),
        output.replace("Yes", "Oui"),
        output.replace("3", "-1"),
    ] {
        assert_eq!(Store::parse(&bad), None);
    }
}
