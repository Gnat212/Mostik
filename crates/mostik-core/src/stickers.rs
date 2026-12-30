//! Sticker identifiers and account settings. The pictures stay on the public file host.

use crate::Sticker;
use serde::{Deserialize, Serialize};

pub const BATCH: usize = 16;

pub fn valid_pack_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && !id.chars().any(|c| c.is_control() || c.is_whitespace())
}

impl Sticker {
    /// An older message can display without a pack, but cannot be sent that way.
    pub fn sendable(&self) -> bool {
        valid_pack_id(&self.set_id) && self.url("small").is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickerItem {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickerPack {
    pub id: String,
    pub title: String,
    pub description: String,
    pub cover: Option<String>,
    pub stickers: Vec<StickerItem>,
}

impl StickerPack {
    pub fn sticker(&self, id: &str) -> Sticker {
        Sticker {
            id: id.into(),
            set_id: self.id.clone(),
        }
    }

    pub fn thumbnail(&self) -> Option<Sticker> {
        self.cover
            .as_deref()
            .or_else(|| self.stickers.first().map(|s| s.id.as_str()))
            .map(|id| self.sticker(id))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickerList {
    pub ids: Vec<String>,
    pub version: u64,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickerSettings {
    /// Missing or malformed settings are distinct from an explicitly empty list.
    pub list: Option<StickerList>,
    pub override_ids: Option<Vec<String>>,
    pub disabled: bool,
    pub hide_recent: bool,
}

impl StickerSettings {
    pub fn ids(&self) -> Option<&[String]> {
        self.override_ids
            .as_deref()
            .or_else(|| self.list.as_ref().map(|l| l.ids.as_slice()))
    }

    /// The initial snapshot, a refresh and StateSync can arrive in any order.
    pub fn accept(&mut self, list: StickerList) -> bool {
        if self.list.as_ref().is_some_and(|old| old.version >= list.version) {
            return false;
        }
        self.list = Some(list);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_is_known_and_old_lists_cannot_resurrect_a_removed_pack() {
        let mut settings = StickerSettings::default();
        assert_eq!(settings.ids(), None);
        assert!(settings.accept(StickerList {
            ids: vec![],
            version: 7
        }));
        assert!(!settings.accept(StickerList {
            ids: vec!["old".into()],
            version: 6
        }));
        assert_eq!(settings.ids(), Some([].as_slice()));
        settings.override_ids = Some(vec!["forced".into()]);
        assert_eq!(settings.ids().unwrap(), ["forced"]);
    }
}
