use gpui_kit::{AssetSource, SharedString};
use std::borrow::Cow;

pub struct ClaimAssets;

const APP_ICON_SVG: &str = include_str!("../../../packaging/macos/app-icon.svg");

impl AssetSource for ClaimAssets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        match path {
            "images/app-icon.svg" => Ok(Some(Cow::Borrowed(APP_ICON_SVG.as_bytes()))),
            _ => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        let mut items = gpui_kit::assets::Assets.list(path)?;
        let key = "images/app-icon.svg";
        if key.starts_with(path) {
            let shared: SharedString = key.into();
            if !items.iter().any(|item| item == &shared) {
                items.push(shared);
            }
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_icon_svg_loads_from_claim_assets() {
        let loaded = ClaimAssets.load("images/app-icon.svg").unwrap();
        let bytes = loaded.expect("app-icon.svg must exist");
        let svg = String::from_utf8(bytes.into_owned()).unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("#0F766E"));
    }
}
