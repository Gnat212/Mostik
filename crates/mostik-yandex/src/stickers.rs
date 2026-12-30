//! Telemost web 3.12.6 reads the ordered ids from a synced setting and resolves
//! them on the public file host. Never write back a partially parsed setting.

use mostik_core::{
    Sticker,
    stickers::{StickerItem, StickerList, StickerPack, valid_pack_id},
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

use crate::convert::MAX_SAFE_INTEGER;

pub const BUCKET: &str = "sticker_packs";

pub(crate) fn ids<'a>(input: impl IntoIterator<Item = &'a str>) -> Option<Vec<String>> {
    let mut seen = HashSet::new();
    input
        .into_iter()
        .filter(|id| seen.insert(*id))
        .map(|id| valid_pack_id(id).then(|| id.to_owned()))
        .collect()
}

fn pack_ids(value: &Value) -> Option<Vec<String>> {
    let raw = value["sticker_packs"].as_array()?;
    ids(raw.iter().map(|v| v.as_str().unwrap_or_default()))
}

/// Write only a real membership change to a complete, versioned setting.
pub fn edit_sticker_list(value: &mut Value, version: Option<u64>, id: &str, add: bool) -> bool {
    if version.is_none_or(|v| v > MAX_SAFE_INTEGER) || !valid_pack_id(id) {
        return false;
    }
    let Some(mut ids) = pack_ids(value) else {
        return false;
    };
    if ids.iter().any(|x| x == id) == add {
        return false;
    }
    if add {
        ids.push(id.into());
    } else {
        ids.retain(|x| x != id);
    }
    value["sticker_packs"] = json!(ids);
    true
}

pub fn list(bucket: &Value) -> Option<StickerList> {
    Some(StickerList {
        ids: pack_ids(&bucket["bucket_value"])?,
        version: bucket["version"].as_u64().filter(|v| *v <= MAX_SAFE_INTEGER)?,
    })
}

pub(crate) fn catalogue(data: &Value, requested: &[String]) -> Option<Vec<StickerPack>> {
    if data.get("status").is_some_and(|s| s != "ok") {
        return None;
    }
    let mut found = HashMap::new();
    for pack in data["data"].as_array()? {
        let Some(id) = pack["id"].as_str().filter(|id| requested.iter().any(|p| p == id)) else {
            continue;
        };
        let image = |v: &Value| {
            let item = Sticker {
                id: v.as_str()?.into(),
                set_id: id.into(),
            };
            item.sendable().then_some(item.id)
        };
        let mut seen = HashSet::new();
        let stickers: Vec<_> = pack["stickers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| {
                let id = image(&s["id"])?;
                seen.insert(id.clone()).then(|| StickerItem {
                    id,
                    text: s["text"].as_str().unwrap_or_default().into(),
                })
            })
            .collect();
        if stickers.is_empty() {
            continue;
        }
        found.entry(id).or_insert_with(|| StickerPack {
            id: id.into(),
            title: pack["title"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(id)
                .into(),
            description: pack["description"].as_str().unwrap_or_default().into(),
            cover: image(&pack["cover"]),
            stickers,
        });
    }
    Some(requested.iter().filter_map(|id| found.remove(id.as_str())).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_malformed_or_empty() {
        for value in [
            json!({}),
            json!({"sticker_packs":["a",null]}),
            json!({"sticker_packs":[" "]}),
        ] {
            assert!(pack_ids(&value).is_none());
        }
        assert!(pack_ids(&json!({"sticker_packs":[]})).unwrap().is_empty());
        assert_eq!(pack_ids(&json!({"sticker_packs":["b","a","b"]})).unwrap(), ["b", "a"]);
        assert!(list(&json!({"bucket_value":{"sticker_packs":[]}})).is_none());
    }

    #[test]
    fn sticker_membership_preserves_unrelated_changes_and_requires_a_complete_base() {
        let mut value = json!({"other":42,"sticker_packs":["a","b"]});
        assert!(!edit_sticker_list(&mut value, None, "b", false));
        assert!(edit_sticker_list(&mut value, Some(8), "c", true));
        assert!(!edit_sticker_list(&mut value, Some(9), "c", true));
        assert!(edit_sticker_list(&mut value, Some(9), "b", false));
        assert_eq!(value, json!({"other":42,"sticker_packs":["a","c"]}));
        for mut bad in [json!({}), json!({"sticker_packs":["a",3]})] {
            let before = bad.clone();
            assert!(!edit_sticker_list(&mut bad, Some(1), "b", true));
            assert_eq!(bad, before);
        }
    }

    #[test]
    fn valid_items_survive_a_partial_catalogue_in_account_order() {
        let reply = json!({"status":"ok","data":[
            {"id":"a","cover":"../x","stickers":[{"id":"bad?"},{"id":"a/1","text":"🐾"},{"id":"a/1"}]},
            {"id":"b","stickers":null},
            {"id":"c","title":"C","cover":"c/icon","stickers":[{"id":"c/2"}]},
            {"id":"other","stickers":[{"id":"ok"}]}
        ]});
        let got = catalogue(&reply, &["c".into(), "a".into(), "b".into()]).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].thumbnail().unwrap().id, "c/icon");
        assert_eq!(got[1].thumbnail().unwrap().id, "a/1");
        assert_eq!(got[1].stickers.len(), 1);
        assert_eq!(got[1].stickers[0].text, "🐾");
        assert!(catalogue(&json!({"status":"error","data":[]}), &[]).is_none());
    }
}
