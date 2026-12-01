use crate::ocr::Review;
use crate::store::Store;
use leptos::{ev, prelude::*};

/// Pop-up listing the notes OCR suggested for an image; the user picks and edits them,
/// chooses which central bubble each one connects to, then adds them.
#[component]
pub fn OcrReview() -> impl IntoView {
    let store = expect_context::<Store>();
    move || store.review.get().map(|r| view! { <ReviewCard review=r /> })
}

#[component]
fn ReviewCard(review: Review) -> impl IntoView {
    let store = expect_context::<Store>();
    // (ticked, text, parent id; "" = the new image bubble)
    let rows = RwSignal::new(review.suggestions.iter().map(|s| (s.sure, s.text.clone(), String::new())).collect::<Vec<_>>());
    let unsure = review.suggestions.iter().filter(|s| !s.sure).count();
    let chosen = Memo::new(move |_| rows.with(|r| r.iter().filter(|(on, t, _)| *on && !t.trim().is_empty()).count()));
    let (name, thumb) = (StoredValue::new(review.name.clone()), StoredValue::new(review.thumb.clone()));
    let centrals = StoredValue::new(store.centrals());
    let has_centrals = centrals.with_value(|c| !c.is_empty());

    let has_image = !review.thumb.is_empty(); // pasted text has no image
    let keep_image = RwSignal::new(has_image);
    let cancel = move || store.review.set(None);
    let add = move || {
        let notes: Vec<(String, String)> = rows.with_untracked(|r| {
            r.iter()
                .filter(|(on, t, _)| *on && !t.trim().is_empty())
                .map(|(_, t, p)| (t.trim().to_string(), p.clone()))
                .collect()
        });
        if !keep_image.get_untracked() && notes.is_empty() {
            return; // nothing selected
        }
        store.add_image(&name.get_value(), keep_image.get_untracked().then(|| thumb.get_value()), &notes);
        store.review.set(None);
    };
    let set_all = move |on: bool| rows.update(|r| r.iter_mut().for_each(|row| row.0 = on));

    let esc = window_event_listener(ev::keydown, move |e| if e.key() == "Escape" { cancel() });
    on_cleanup(move || esc.remove());

    // <option>s for a "connect to" dropdown; `selected` is the current parent id.
    let options = move |selected: String| {
        let new_label = if keep_image.get() { "This image (new)".to_string() } else { format!("New bubble \"{}\"", name.get_value()) };
        let mut opts = vec![view! { <option value="" selected=selected.is_empty()>{new_label}</option> }.into_any()];
        centrals.with_value(|c| {
            for (id, label) in c {
                let sel = *id == selected;
                opts.push(view! { <option value=id.clone() selected=sel>{label.clone()}</option> }.into_any());
            }
        });
        opts
    };

    let n = review.suggestions.len();
    let list = (0..n)
        .map(|i| {
            let on = move || rows.with(|r| r[i].0);
            let tag = (!review.suggestions[i].sure).then(|| view! { <span class="unsure" title="OCR was not confident about this text">"check"</span> });
            view! {
                <label class=move || if on() { "suggestion" } else { "suggestion off" }>
                    <input type="checkbox" prop:checked=on
                        on:change=move |e| { let v = event_target_checked(&e); rows.update(|r| r[i].0 = v) } />
                    <div class="sugg-body">
                        <textarea class="panel-text" rows="2" prop:value=rows.with_untracked(|r| r[i].1.clone())
                            on:input=move |e| { let v = event_target_value(&e); rows.update(|r| r[i].1 = v) }></textarea>
                        <Show when=move || has_centrals>
                            <div class="connect-to">
                                <span>"Connect to"</span>
                                <select class="panel-input" prop:value=move || rows.with(|r| r[i].2.clone())
                                    on:change=move |e| { let v = event_target_value(&e); rows.update(|r| r[i].2 = v) }>
                                    {move || options(rows.with_untracked(|r| r[i].2.clone()))}
                                </select>
                            </div>
                        </Show>
                    </div>
                    {tag}
                </label>
            }
        })
        .collect_view();

    view! {
        <div class="modal-backdrop">
            <div class="modal" role="dialog" aria-modal="true" aria-label="Pick notes">
                <div class="modal-head">
                    <Show when=move || has_image>
                    <label class=move || if keep_image.get() { "suggestion image-pick" } else { "suggestion image-pick off" }
                        title="Add the image itself (untick to leave it out)">
                        <input type="checkbox" prop:checked=move || keep_image.get()
                            on:change=move |e| keep_image.set(event_target_checked(&e)) />
                        <img class="modal-thumb" src=thumb.get_value() alt="Uploaded image" />
                    </label>
                    </Show>
                    <div>
                        <div class="panel-title">{review.name.clone()}</div>
                        <div class="muted">
                            {if n == 0 { "No readable text found.".to_string() }
                             else {
                                 let s = if n == 1 { "" } else { "s" };
                                 let extra = if unsure > 0 { format!(" · {unsure} unclear, left unticked") } else { String::new() };
                                 format!("{n} piece{s} of text found{extra} · tick the ones to add, edit any text")
                             }}
                        </div>
                    </div>
                </div>
                <Show when=move || { n > 0 && has_centrals }>
                    <div class="connect-to">
                        <span>"Connect all to"</span>
                        <select class="panel-input"
                            on:change=move |e| { let v = event_target_value(&e); rows.update(|r| r.iter_mut().for_each(|row| row.2 = v.clone())) }>
                            {move || options(String::new())}
                        </select>
                    </div>
                </Show>
                <Show when=move || { n > 1 }>
                    <div class="modal-links">
                        <button class="link" on:click=move |_| set_all(true)>"Select all"</button>
                        <button class="link" on:click=move |_| set_all(false)>"Select none"</button>
                    </div>
                </Show>
                <div class="modal-list">{list}</div>
                <div class="modal-actions">
                    <button class="btn" on:click=move |_| cancel()>"Cancel"</button>
                    <button class="btn primary" disabled=move || !keep_image.get() && chosen.get() == 0 on:click=move |_| add()>
                        {move || {
                            let notes = match chosen.get() { 1 => "1 note".to_string(), c => format!("{c} notes") };
                            match (keep_image.get(), chosen.get()) {
                                (true, 0) => "Add image only".to_string(),
                                (true, _) => format!("Add image + {notes}"),
                                (false, 0) => "Nothing selected".to_string(),
                                (false, _) => format!("Add {notes}"),
                            }
                        }}
                    </button>
                </div>
            </div>
        </div>
    }
}
