//! Sticker picker for message composers, suggestions and the received pack dialog.
use leptos::prelude::*;
use mostik_core::{Sticker, stickers::StickerPack};

use crate::{
    app::{
        Ctx,
        drafts::{self, Draft, DraftKey},
    },
    i18n::tr,
    modal::Modal,
    ops::{self, stickers::*},
    storage,
};

pub fn demo_glyph(item: &Sticker) -> String {
    demo_pack(&item.set_id)
        .and_then(|pack| pack.stickers.into_iter().find(|s| s.id == item.id))
        .map_or_else(|| "🐱".into(), |s| s.text)
}

fn picture(c: Ctx, item: &Sticker, alt: &str) -> AnyView {
    if !c.live {
        return view! { <span aria-hidden="true">{demo_glyph(item)}</span> }.into_any();
    }
    let src = item.url("small");
    view! {<img src=src loading="lazy" decoding="async" alt=alt.to_owned()/>}.into_any()
}

fn cell(c: Ctx, item: Sticker, hint: &str, pick: Callback<Sticker>) -> AnyView {
    let label = if hint.is_empty() {
        tr().sticker_send.to_owned()
    } else {
        format!("{} {hint}", tr().sticker_send)
    };
    let image = picture(c, &item, hint);
    view! {
        <button class="stk-cell" aria-label=label.clone() title=label on:click=move |_| pick.run(item.clone())>
            {image}
        </button>
    }
    .into_any()
}

/// Move among the four columns without tabbing through every preceding row.
fn grid_key(e: leptos::ev::KeyboardEvent) {
    use wasm_bindgen::JsCast;
    let step: i32 = match e.key().as_str() {
        "ArrowUp" => -4,
        "ArrowDown" => 4,
        "ArrowLeft" => -1,
        "ArrowRight" => 1,
        _ => return,
    };
    let Some(mut el) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else {
        return;
    };
    e.prevent_default();
    for _ in 0..step.unsigned_abs() {
        let next = if step > 0 {
            el.next_element_sibling()
        } else {
            el.previous_element_sibling()
        };
        let Some(next) = next else {
            return;
        };
        el = next;
    }
    if let Some(button) = el.dyn_ref::<web_sys::HtmlElement>() {
        let _ = button.focus();
    }
}

fn buttons(c: Ctx, pack: &StickerPack, pick: Callback<Sticker>) -> AnyView {
    pack.stickers
        .iter()
        .map(|s| cell(c, pack.sticker(&s.id), &s.text, pick))
        .collect_view()
        .into_any()
}

fn ids(c: Ctx) -> Memo<Option<Vec<String>>> {
    Memo::new(move |_| c.snap.with(|s| s.stickers.ids().map(<[_]>::to_vec)))
}

fn status(c: Ctx, wanted: Memo<Option<Vec<String>>>, has_any: bool) -> AnyView {
    let ids = wanted.get();
    let (loading, retry) = c.sticker_catalog.with(|cat| {
        (
            cat.loading(ids.as_deref()),
            ids.as_ref().is_none_or(|ids| cat.needs_retry(ids)),
        )
    });
    let text = if loading {
        tr().loading
    } else if retry && has_any {
        tr().stickers_partial
    } else if retry {
        tr().stickers_error
    } else if has_any {
        return ().into_any();
    } else if ids.as_ref().is_some_and(|ids| !ids.is_empty())
        || c.snap
            .with(|s| s.stickers.list_absent || s.stickers.override_ids.is_some())
    {
        tr().stickers_unavailable
    } else {
        tr().stickers_empty
    };
    view! {
        <div class="stk-status" role="status">{text}
            {(!loading && retry).then(|| view! {
                <button class="btn small" on:click=move |_| load(c, wanted.get_untracked())>{tr().retry}</button>
            })}
        </div>
    }
    .into_any()
}

#[component]
pub fn Picker(pick: Callback<Sticker>, blocked: bool) -> impl IntoView {
    if blocked {
        return view! { <div class="stk-status" role="status">{tr().stickers_options}</div> }.into_any();
    }
    let c = expect_context::<Ctx>();
    let wanted = ids(c);
    Effect::new(move |_| load(c, wanted.get()));
    let recent = recent(c);
    // An empty tab id means Recent. A pack id is always nonempty.
    let tab = RwSignal::new(storage::load::<String>(ACTIVE).unwrap_or_default());
    let choose = move |id: String| {
        storage::save(ACTIVE, &id);
        tab.set(id);
    };
    let has_recent = !recent.is_empty();
    let available = Memo::new(move |_| {
        let ids = wanted.get().unwrap_or_default();
        c.sticker_catalog
            .with(|cat| ids.iter().filter_map(|id| cat.get(id).cloned()).collect::<Vec<_>>())
    });
    let selected = Memo::new(move |_| {
        let id = tab.get();
        available.with(|packs| {
            if packs.iter().any(|p| p.id == id) {
                id
            } else if has_recent {
                String::new()
            } else {
                packs.first().map_or_else(String::new, |p| p.id.clone())
            }
        })
    });
    let content = move || {
        let id = selected.get();
        let pack = available.with(|packs| packs.iter().find(|p| p.id == id).cloned());
        let (title, grid) = if let Some(pack) = pack {
            (pack.title.clone(), buttons(c, &pack, pick))
        } else if has_recent {
            (
                tr().status_recent.to_owned(),
                recent
                    .iter()
                    .cloned()
                    .map(|s| cell(c, s, "", pick))
                    .collect_view()
                    .into_any(),
            )
        } else {
            return ().into_any();
        };
        view! {
            <div class="stk-body">
                <div class="stk-title">{title}</div>
                <div class="stk-grid" on:keydown=grid_key>{grid}</div>
            </div>
        }
        .into_any()
    };
    view! {
        <div class="stk-picker">
            <div class="stk-tabs">
                {has_recent.then(|| view! {
                    <button title=tr().status_recent aria-label=tr().status_recent
                        aria-pressed=move || selected.with(String::is_empty).to_string()
                        on:click=move |_| choose(String::new())>"🕘"</button>
                })}
                {move || available.get().into_iter().map(|pack| {
                    let id = pack.id.clone();
                    let active = id.clone();
                    let title = pack.title.clone();
                    let cover = pack.thumbnail().map(|s| picture(c, &s, &title));
                    view! { <button title=title.clone() aria-label=title
                        aria-pressed=move || selected.with(|s| s == &active).to_string()
                        on:click=move |_| choose(id.clone())>{cover}</button>}
                }).collect_view()}
            </div>
            {content}
            {move || status(c, wanted, has_recent || available.with(|packs| !packs.is_empty()))}
        </div>
    }
    .into_any()
}

#[component]
pub fn PackDialog(id: String) -> impl IntoView {
    let c = expect_context::<Ctx>();
    let id = StoredValue::new(id);
    let wanted = Memo::new(move |_| Some(vec![id.get_value()]));
    load(c, wanted.get_untracked());
    let pack = Memo::new(move |_| c.sticker_catalog.with(|cat| cat.get(&id.get_value()).cloned()));
    let close = move |_| c.sticker_preview.set(None);
    let busy = RwSignal::new(false);
    let failed = RwSignal::new(false);
    let membership_state = Memo::new(move |_| {
        c.snap.with(|s| {
            if s.stickers.disabled || s.stickers.override_ids.is_some() {
                return None;
            }
            s.stickers.list.as_ref().map(|list| list.ids.contains(&id.get_value()))
        })
    });
    let mine = ids(c);
    if mine.with_untracked(Option::is_none) {
        load(c, None);
    }
    let change = move |_| {
        if let Some(has) = membership_state.get_untracked() {
            membership(c, id.get_value(), !has, busy, failed);
        }
    };
    view! {
        <Modal class="stk-modal" on_close=Callback::new(close)>
            <header><h2>{move || pack.get().map_or_else(|| tr().sticker_pack.to_owned(), |p| p.title.clone())}</h2></header>
            {move || pack.get().map(|p| {
                let tiles = p.stickers.iter().map(|s| {
                    let image = picture(c, &p.sticker(&s.id), &s.text);
                    view! { <div class="stk-cell" title=s.text.clone()>{image}</div>}
                }).collect_view();
                view! {
                    {(!p.description.is_empty()).then(|| view! {<p>{p.description.clone()}</p>})}
                    <div class="stk-grid">{tiles}</div>
                }
            })}
            {move || status(c, wanted, pack.get().is_some())}
            {move || (pack.get().is_some() && mine.with(Option::is_none)).then(|| status(c, mine, false))}
            {move || failed.get().then(|| view! {<p role="alert">{tr().sticker_save_error}</p>})}
            <div class="modal-actions">
                <button class="btn" on:click=move |_| close(())>{tr().close}</button>
                {move || membership_state.get().filter(|_| pack.get().is_some()).map(|has| view! {
                    <button class=if has {"btn"} else {"btn primary"} disabled=move || busy.get() on:click=change>
                        {if has { tr().sticker_remove } else { tr().sticker_add }}
                    </button>
                })}
            </div>
        </Modal>
    }
}

/// Picking a suggestion clears the emoji. Never clear a text awaiting confirmation.
fn suggestion_glyph(draft: &Draft) -> Option<String> {
    if draft.blocks_stickers() || draft.retry.is_some() || draft.schedule_retry.is_some() {
        return None;
    }
    emojis::get(&draft.text).map(|_| draft.text.clone())
}

#[component]
pub fn Suggestions(target: Memo<Option<DraftKey>>) -> impl IntoView {
    let c = expect_context::<Ctx>();
    let query = Memo::new(move |_| {
        let key = target.get()?;
        let glyph = c.drafts.with(|d| suggestion_glyph(d.get(&key)?))?;
        Some((key, glyph))
    });
    let wanted = ids(c);
    Effect::new(move |_| {
        if query.with(Option::is_some) {
            load(c, wanted.get());
        }
    });
    move || {
        let (key, glyph) = query.get()?;
        let ids = wanted.get()?;
        let hits = c.sticker_catalog.with(|cat| cat.suggestions(&ids, &glyph));
        if hits.is_empty() {
            return None;
        }
        let pick = Callback::new(move |item| {
            if query.with_untracked(|q| q.as_ref().is_some_and(|(k, text)| k == &key && text == &glyph))
                && ops::send_sticker(c, &key, item)
                && drafts::get(c, &key).text == glyph
            {
                drafts::set_text(c, &key, "", None);
            }
        });
        Some(view! {
            <div class="stk-suggest" on:mousedown=|e| e.prevent_default()>
                {hits.into_iter().map(|s| cell(c, s, "", pick)).collect_view()}
            </div>
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mostik_ipc::cmd::TextSend;

    #[test]
    fn suggestions_need_one_emoji_without_send_options_or_unconfirmed_text() {
        let mut draft = Draft::default();
        for text in ["", "hi", "🐱🐱", "🐱 ", "hello 🐱"] {
            draft.text = text.into();
            assert_eq!(suggestion_glyph(&draft), None, "{text:?}");
        }
        for text in ["🐱", "👩🏽‍💻"] {
            draft.text = text.into();
            assert_eq!(suggestion_glyph(&draft).as_deref(), Some(text));
        }
        draft.options.silent = true;
        assert!(suggestion_glyph(&draft).is_none());
        draft.options.silent = false;
        draft.options.important = true;
        assert!(suggestion_glyph(&draft).is_none());
        draft.options.important = false;
        let send = TextSend {
            id: "one".into(),
            part: 0,
        };
        draft.schedule_retry = Some(send.clone());
        assert!(suggestion_glyph(&draft).is_none());
        draft.schedule_retry = None;
        draft.retry = Some(drafts::TextRetry {
            send,
            parts: [draft.text.clone()].into(),
            before: None,
        });
        assert!(suggestion_glyph(&draft).is_none());
    }
}
