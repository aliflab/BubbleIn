use crate::drive::{self, DriveFile};
use crate::store::Store;
use leptos::prelude::*;

/// Google Drive pop-up: set up the client ID, save/link this board, open a CSV from Drive.
#[component]
pub fn DriveBox() -> impl IntoView {
    let store = expect_context::<Store>();
    move || store.drive_open.get().then(|| view! { <DriveDialog /> })
}

#[component]
fn DriveDialog() -> impl IntoView {
    let store = expect_context::<Store>();
    let busy = RwSignal::new(false);
    let msg = RwSignal::new(None::<Result<String, String>>);
    let files = RwSignal::new(None::<Vec<DriveFile>>);
    let client = move || store.drive.with(|d| d.client());
    let linked = move || {
        let a = store.active.get();
        store.drive.with(|d| d.files.contains_key(&a))
    };
    let close = move || store.drive_open.set(false);
    let origin = window().location().origin().unwrap_or_default();

    let set_client = move |v: String| {
        store.drive.update(|d| d.client_id = v.trim().to_string());
        store.drive.with_untracked(|d| d.save());
        files.set(None);
    };
    let save = move || {
        busy.set(true);
        msg.set(None);
        leptos::task::spawn_local(async move {
            let res = store.sync_drive().await;
            busy.set(false);
            msg.set(Some(res.map(|_| "Saved to Google Drive. The Save button now updates this file too.".into())));
        });
    };
    let unlink = move || {
        let a = store.active.get_untracked();
        store.drive.update(|d| { d.files.remove(&a); });
        store.drive.with_untracked(|d| d.save());
        msg.set(Some(Ok("Unlinked. The file stays in Drive; Save now only saves in this browser.".into())));
    };
    let browse = move || {
        busy.set(true);
        msg.set(None);
        leptos::task::spawn_local(async move {
            let res = drive::list(&client()).await;
            busy.set(false);
            match res {
                Ok(v) => files.set(Some(v)),
                Err(e) => msg.set(Some(Err(e))),
            }
        });
    };
    let open = move |id: String| {
        busy.set(true);
        msg.set(None);
        leptos::task::spawn_local(async move {
            let res = store.open_from_drive(&id).await;
            busy.set(false);
            match res {
                Ok(()) => close(),
                Err(e) => msg.set(Some(Err(e))),
            }
        });
    };
    let no_client = move || client().is_empty();

    view! {
        <div class="modal-backdrop" on:keydown=move |e| if e.key() == "Escape" { close() }>
            <div class="modal drive-modal" role="dialog" aria-modal="true" aria-label="Google Drive">
                <div class="panel-title">"Google Drive"</div>
                <div class="panel-label">"Google OAuth client ID"</div>
                <input class="panel-input" spellcheck="false" autocomplete="off" aria-label="Google OAuth client ID"
                    placeholder="1234-abc.apps.googleusercontent.com"
                    prop:value=client on:change=move |e| set_client(event_target_value(&e)) />
                <Show when=no_client>
                    <div class="muted chat-note">
                        "One-time setup in Google Cloud: enable the Google Drive API, then create an OAuth client ID of type "
                        <b>"Web application"</b>" with "<code>{origin.clone()}</code>" as an authorized JavaScript origin, and paste it here. "
                        <a href="https://console.cloud.google.com/apis/credentials" target="_blank" rel="noopener noreferrer">"Open Google Cloud"</a>
                    </div>
                </Show>

                <div class="panel-label">"This board"</div>
                <div class="muted">{move || if linked() {
                    "Linked to a CSV in your Drive. The Save button (Ctrl+S) updates it."
                } else {
                    "Not on Drive yet."
                }}</div>
                <div class="modal-actions">
                    <button class="btn primary" disabled=move || busy.get() || no_client() on:click=move |_| save()>
                        {move || if linked() { "Update on Drive" } else { "Save to Drive" }}
                    </button>
                    <Show when=linked>
                        <button class="btn" disabled=move || busy.get() on:click=move |_| unlink()>"Unlink"</button>
                    </Show>
                </div>

                <div class="panel-label">"Open from Drive"</div>
                <button class="btn" disabled=move || busy.get() || no_client() on:click=move |_| browse()>
                    {move || if files.with(Option::is_some) { "Refresh list" } else { "Show CSVs in my Drive" }}
                </button>
                {move || files.get().map(|v| if v.is_empty() {
                    view! { <div class="muted chat-note">"No CSVs found. BubbleIn can only see files it saved or opened itself."</div> }.into_any()
                } else {
                    view! {
                        <div class="modal-list drive-files">
                            {v.into_iter().map(|f| {
                                let id = f.id.clone();
                                view! {
                                    <button class="drive-file" disabled=move || busy.get() title="Open as a new board, linked to this file"
                                        on:click=move |_| open(id.clone())>
                                        <span>{f.name}</span>
                                        <span class="muted">{f.modified.get(..10).unwrap_or_default().to_string()}</span>
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    }.into_any()
                })}

                {move || msg.get().map(|r| match r {
                    Ok(m) => view! { <div class="key-test ok" role="status">"✓ "{m}</div> }.into_any(),
                    Err(e) => view! { <div class="key-test fail" role="alert">"✕ "{e}</div> }.into_any(),
                })}
                <Show when=move || busy.get()>
                    <div class="muted" role="status">"Working… (a Google sign-in pop-up may open)"</div>
                </Show>
                <div class="modal-actions">
                    <button class="btn" on:click=move |_| close()>"Close"</button>
                </div>
            </div>
        </div>
    }
}
