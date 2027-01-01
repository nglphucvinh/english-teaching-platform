//! Organization of private speaking reviews. Never used as course or learner identity.
use super::*;
#[path = "folder_history.rs"]
mod history;
pub(super) use history::LibraryView;

const NEW: i64 = -2;
const ALL: i64 = -1;
const UNGROUPED: i64 = 0;

#[derive(Clone, Deserialize)]
pub(super) struct Folder {
    id: i64,
    name: String,
    revision: i64,
    total: usize,
    busy: bool,
    stamp: String,
}

#[derive(Clone, Copy, Serialize)]
struct Placement {
    id: i64,
    version: i64,
    destination: i64,
}

impl Item {
    fn placement(&self) -> Placement {
        Placement {
            id: self.id,
            version: self.folder_version.unwrap_or_default(),
            destination: self.folder_id.unwrap_or(UNGROUPED),
        }
    }
}

#[derive(Clone)]
enum Action {
    Create { upload: bool },
    Rename(Folder),
    Remove(Folder),
    Move(Vec<Placement>),
}

#[derive(Clone, Copy)]
pub(super) struct Library {
    folders: RwSignal<Vec<Folder>>,
    current: RwSignal<i64>,
    pub(super) upload: RwSignal<i64>,
    search: RwSignal<String>,
    part: RwSignal<String>,
    sort: RwSignal<String>,
    notice: RwSignal<String>,
    undo: RwSignal<Vec<Placement>>,
    modal: NodeRef<leptos::html::Dialog>,
    action: RwSignal<Option<Action>>,
    error: RwSignal<&'static str>,
}

impl Library {
    pub(super) fn new() -> Self {
        Self {
            folders: RwSignal::new(vec![]),
            current: RwSignal::new(ALL),
            upload: RwSignal::new(UNGROUPED),
            search: RwSignal::new(String::new()),
            part: RwSignal::new(String::new()),
            sort: RwSignal::new("new".into()),
            notice: RwSignal::new(String::new()),
            undo: RwSignal::new(vec![]),
            modal: NodeRef::new(),
            action: RwSignal::new(None),
            error: RwSignal::new(""),
        }
    }
    pub(super) fn refresh(self, folders: Vec<Folder>) {
        let current = self.current.get_untracked();
        if current > 0 && !folders.iter().any(|f| f.id == current) {
            self.select(ALL);
        }
        self.folders.set(folders);
    }
    pub(super) fn start(self) {
        self.upload.set(self.current.get_untracked().max(UNGROUPED));
        self.clear_notice();
    }
    pub(super) fn uploaded(self) {
        // Keep All reviews broad. If a folder was overridden, show the new location.
        if self.current.get_untracked() != ALL {
            self.select(self.upload.get_untracked());
        } else {
            self.select(ALL);
        }
    }
    pub(super) fn clear_notice(self) {
        self.notice.set(String::new());
        self.undo.set(vec![]);
    }
    fn select(self, id: i64) {
        self.current.set(id);
        self.search.set(String::new());
        self.part.set(String::new());
    }
    fn label(self, id: i64) -> String {
        match id {
            ALL => "All reviews".into(),
            UNGROUPED => "Ungrouped".into(),
            _ => self.folders.with_untracked(|fs| {
                fs.iter()
                    .find(|f| f.id == id)
                    .map(|f| f.name.clone())
                    .unwrap_or_default()
            }),
        }
    }
    fn open(self, action: Action) {
        self.error.set("");
        self.action.set(Some(action));
        request_animation_frame(move || {
            if let Some(dialog) = self.modal.get_untracked() {
                let _ = dialog.show_modal();
            }
        });
    }
    fn close(self) {
        if let Some(dialog) = self.modal.get_untracked() {
            dialog.close();
        }
        self.action.set(None);
    }
}

fn count(n: usize) -> String {
    format!("{n} review{}", if n == 1 { "" } else { "s" })
}

impl Desk {
    fn organize(
        self,
        request: RequestBuilder,
        body: Option<Value>,
        message: String,
        undo: Vec<Placement>,
    ) {
        if self.busy.get_untracked() {
            return;
        }
        let lib = self.library;
        let action = lib.action.get_untracked();
        lib.error.set("");
        self.error.set("");
        self.busy.set(true);
        spawn_local(async move {
            let result=self.api
                .with_validation("Use a unique folder name of 1–60 characters. All reviews and Ungrouped are reserved.")
                .with_conflict("The folder or reviews changed, or processing is still active. Refresh history and try again.")
                .send::<Value>(request,body).await;
            if self.busy.is_disposed() {
                return;
            }
            self.busy.set(false);
            let value = match result {
                Ok(value) => value,
                Err(error) => {
                    if action.is_some() {
                        lib.error.set(error);
                    } else {
                        self.error.set(error);
                    }
                    return;
                }
            };
            lib.close();
            if let Some(Action::Create { upload }) = action {
                let Ok(folder) = serde_json::from_value::<Folder>(value) else {
                    self.error.set("Refresh history to see the new folder.");
                    return;
                };
                if upload {
                    lib.upload.set(folder.id);
                    lib.folders.update(|fs| {
                        fs.push(folder);
                        fs.sort_by_cached_key(|f| f.name.to_lowercase());
                    });
                    return;
                }
                lib.select(folder.id);
            }
            if matches!(action, Some(Action::Remove(_))) {
                self.nav.refresh_checks();
            }
            lib.notice.set(message);
            lib.undo.set(undo);
            self.load(None, None);
        });
    }
    fn move_to(self, mut before: Vec<Placement>, destination: i64) {
        before.retain(|p| p.destination != destination);
        if before.is_empty() {
            return;
        }
        let moves = before
            .iter()
            .map(|p| Placement { destination, ..*p })
            .collect::<Vec<_>>();
        let message = format!(
            "Moved {} to {}.",
            count(before.len()),
            self.library.label(destination)
        );
        for p in &mut before {
            p.version += 1;
        }
        self.organize(
            Request::put(&format!("{}/move", self.url())),
            Some(json!(moves)),
            message,
            before,
        );
    }
}

#[component]
pub(super) fn Picker(desk: Desk) -> impl IntoView {
    let lib = desk.library;
    view! {
        <div class="folder-picker">
            <label>"Folder (optional)"
                <select on:change=move|e|lib.upload.set(number(&e))>
                    <option value="0" prop:selected=move||lib.upload.get()==UNGROUPED>"Ungrouped"</option>
                    {move||lib.folders.get().into_iter().map(|f|view!{
                        <option value=f.id.to_string() prop:selected=move||lib.upload.get()==f.id>{f.name}</option>
                    }).collect_view()}
                </select>
            </label>
            <button type="button" class="link-button" on:click=move|_|lib.open(Action::Create{upload:true})>"New folder"</button>
        </div>
    }
}

fn number(e: &web_sys::Event) -> i64 {
    event_target_value(e).parse().unwrap_or(ALL)
}

#[component]
pub(super) fn Dialog(desk: Desk) -> impl IntoView {
    let lib = desk.library;
    view! {
        <dialog node_ref=lib.modal class="voice-confirm folder-dialog" aria-labelledby="folder-title"
            on:cancel=move|event:web_sys::Event|if desk.busy.get_untracked(){event.prevent_default()}else{lib.action.set(None)}>
            {move||lib.action.get().map(|action|view!{<FolderForm desk=desk action=action/>})}
        </dialog>
    }
}

#[component]
fn FolderForm(desk: Desk, action: Action) -> impl IntoView {
    let lib = desk.library;
    let input = RwSignal::new(match &action {
        Action::Rename(f) => f.name.clone(),
        _ => String::new(),
    });
    let no_folders = lib.folders.with_untracked(Vec::is_empty);
    let target = RwSignal::new(if no_folders { NEW } else { ALL });
    let destroy = RwSignal::new(false);
    let deleting = matches!(action, Action::Remove(_));
    let naming = matches!(action, Action::Create { .. } | Action::Rename(_));
    let moving = matches!(action, Action::Move(_));
    let (heading, button) = match &action {
        Action::Create { .. } => ("New folder".into(), "Create folder"),
        Action::Rename(_) => ("Rename folder".into(), "Save changes"),
        Action::Remove(f) => (
            format!("Delete “{}”?", f.name),
            if f.total == 0 {
                "Delete folder"
            } else {
                "Delete folder only"
            },
        ),
        Action::Move(items) => (format!("Move {}", count(items.len())), "Move here"),
    };
    let total = if let Action::Remove(f) = &action {
        f.total
    } else {
        0
    };
    let name_field = move || {
        view! {
            <label>"Folder name"
                <input required autofocus maxlength="60" placeholder="e.g. Phuoc" prop:value=move||input.get()
                    on:input=move|e|input.set(event_target_value(&e))/>
            </label>
        }
    };
    let fields=match &action{
        Action::Create{..}|Action::Rename(_)=>name_field().into_any(),
        Action::Move(items)=>{
            let can_move=|id|items.iter().any(|p|p.destination!=id);
            view!{
                <label hidden=no_folders>"Move to"
                    <select disabled=no_folders required autofocus=!no_folders on:change=move|e|target.set(number(&e))>
                        <option value="">"Choose a folder"</option>
                        {can_move(UNGROUPED).then(||view!{<option value="0">"Ungrouped"</option>})}
                        {lib.folders.get_untracked().into_iter().filter(|f|can_move(f.id)).map(|f|view!{
                            <option value=f.id.to_string()>{f.name}</option>
                        }).collect_view()}
                        <option value=NEW.to_string()>"New folder…"</option>
                    </select>
                </label>
                <Show when=move||target.get()==NEW>{name_field}</Show>
            }.into_any()
        }
        Action::Remove(_) if total==0=>view!{<p>"This folder is empty."</p>}.into_any(),
        Action::Remove(f)=>view!{
            <fieldset>
                <legend>{format!("This folder contains {}.",count(total))}</legend>
                <label><input type="radio" name="removal" checked on:change=move|_|destroy.set(false)/>
                    "Keep all reviews"</label>
                <p>"Move them to Ungrouped."</p>
                <label><input type="radio" name="removal" disabled=f.busy on:change=move|_|destroy.set(true)/>
                    "Delete the folder and all reviews"</label>
                {f.busy.then(||view!{<p>"Processing is underway. Refresh history when it finishes."</p>})}
                <p>"This permanently deletes all recordings, transcripts, feedback, scores and pronunciation checks in this folder. This cannot be undone."</p>
            </fieldset>
        }.into_any(),
    };
    let submit = move |e: SubmitEvent| {
        e.prevent_default();
        let base = format!("{}/folders", desk.url());
        let name = input.get_untracked().trim().to_owned();
        match &action {
            Action::Create { .. } => desk.organize(
                Request::post(&base),
                Some(json!({"name":name})),
                "Folder created.".into(),
                vec![],
            ),
            Action::Rename(f) => desk.organize(
                Request::put(&format!("{base}/{}", f.id)),
                Some(json!({"name":name,"revision":f.revision})),
                "Folder renamed.".into(),
                vec![],
            ),
            Action::Remove(f) => {
                let delete = destroy.get_untracked();
                let message = if delete {
                    format!("Deleted the folder and {}.", count(total))
                } else if total == 0 {
                    "Folder deleted.".into()
                } else {
                    format!("Folder deleted. Moved {} to Ungrouped.", count(total))
                };
                desk.organize(
                    Request::delete(&format!(
                        "{base}/{}?stamp={}&delete_reviews={delete}",
                        f.id, f.stamp
                    )),
                    None,
                    message,
                    vec![],
                );
            }
            Action::Move(items) if target.get_untracked() == NEW => {
                let reviews = items
                    .iter()
                    .map(|p| json!({"id":p.id,"version":p.version}))
                    .collect::<Vec<_>>();
                let undo = items
                    .iter()
                    .map(|p| Placement {
                        version: p.version + 1,
                        ..*p
                    })
                    .collect();
                desk.organize(
                    Request::post(&base),
                    Some(json!({"name":name,"reviews":reviews})),
                    format!("Moved {} to {name}.", count(items.len())),
                    undo,
                );
            }
            Action::Move(items) => desk.move_to(items.clone(), target.get_untracked()),
        }
    };
    view! {
        <form on:submit=submit>
            <h2 id="folder-title">{heading}</h2>
            {fields}
            <Show when=move||!lib.error.get().is_empty()><p role="alert" class="error-message">{move||lib.error.get()}</p></Show>
            <div class="course-actions">
                <button type="button" class="secondary-button" autofocus=deleting disabled=move||desk.busy.get() on:click=move|_|lib.close()>"Cancel"</button>
                <button type="submit" class="primary-button" class:confirm-button=move||destroy.get()||deleting&&total==0
                    disabled=move||desk.busy.get()||(naming||moving&&target.get()==NEW)&&input.with(|s|s.trim().is_empty())||moving&&target.get()==ALL>
                    {move||if destroy.get(){format!("Delete folder and {}",count(total))}else if moving&&target.get()==NEW{"Create folder and move".into()}else{button.into()}}
                </button>
            </div>
        </form>
    }
}
