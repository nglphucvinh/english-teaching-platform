use super::*;

#[derive(Clone, Copy)]
struct Browser {
    desk: Desk,
    selected: RwSignal<Vec<Placement>>,
    dragging: RwSignal<Vec<Placement>>,
    over: RwSignal<i64>,
}

impl Browser {
    fn select(self, id: i64) {
        self.selected.set(vec![]);
        self.desk.library.select(id);
    }
    fn cancel_drag(self) {
        self.dragging.set(vec![]);
        self.over.set(ALL);
    }
    fn accepts(self, id: i64) -> bool {
        id != ALL
            && !self.desk.busy.get_untracked()
            && self
                .dragging
                .with_untracked(|items| items.iter().any(|p| p.destination != id))
    }
}

#[component]
fn Location(browser: Browser, id: i64, name: String, total: usize) -> impl IntoView {
    let desk = browser.desk;
    view! {
        <button type="button" disabled=move||desk.busy.get()
            aria-current=move|| (desk.library.current.get()==id).then_some("true")
            class:drop-target=move||id!=ALL && browser.over.get()==id
            on:click=move|_|browser.select(id)
            on:dragover=move|e:web_sys::DragEvent|if browser.accepts(id){
                e.prevent_default();
                if let Some(data)=e.data_transfer(){data.set_drop_effect("move");}
                browser.over.set(id);
            }
            on:dragleave=move|_|browser.over.set(ALL)
            on:drop=move|e:web_sys::DragEvent|if browser.accepts(id){
                e.prevent_default();
                let moves=browser.dragging.get_untracked();
                browser.cancel_drag();
                desk.move_to(moves,id);
            }>
            {(id>0).then(||view!{
                <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                    <path d="M2 5h8l2 3h10v12H2z"/>
                </svg>
            })}
            <span>{name}</span><small>{total}</small>
        </button>
    }
}

#[component]
pub(crate) fn LibraryView(desk: Desk, items: Vec<Item>, states: HistoryStates) -> impl IntoView {
    let lib = desk.library;
    let selected = RwSignal::new(Vec::<Placement>::new());
    let browser = Browser {
        desk,
        selected,
        dragging: RwSignal::new(vec![]),
        over: RwSignal::new(ALL),
    };
    let items = StoredValue::new(items);
    let total = items.with_value(Vec::len);
    let ungrouped = items.with_value(|v| v.iter().filter(|i| i.folder_id.is_none()).count());
    let locations = std::iter::once((ALL, lib.label(ALL), total))
        .chain(std::iter::once((
            UNGROUPED,
            lib.label(UNGROUPED),
            ungrouped,
        )))
        .chain(
            lib.folders
                .get_untracked()
                .into_iter()
                .map(|f| (f.id, f.name, f.total)),
        )
        .collect::<Vec<_>>();
    let names = StoredValue::new(
        locations
            .iter()
            .map(|(id, name, _)| (*id, name.to_lowercase()))
            .collect::<std::collections::BTreeMap<_, _>>(),
    );
    let rows = move || {
        let current = lib.current.get();
        let term = lib.search.get().trim().to_lowercase();
        let part = lib.part.get();
        let sort = lib.sort.get();
        let mut visible = items.with_value(|items| {
            items
                .iter()
                .filter(|item| {
                    let folder = item.folder_id.unwrap_or(UNGROUPED);
                    (current == ALL || folder == current)
                        && (part.is_empty() || item.part == part)
                        && (term.is_empty()
                            || item.title.to_lowercase().contains(&term)
                            || names.with_value(|map| {
                                map.get(&folder).is_some_and(|name| name.contains(&term))
                            }))
                })
                .cloned()
                .collect::<Vec<_>>()
        });
        match sort.as_str() {
            "title" => visible.sort_by_cached_key(|i| i.title.to_lowercase()),
            "old" => visible.sort_by_key(|i| (i.saved_at, i.id)),
            _ => visible.sort_by_key(|i| std::cmp::Reverse((i.saved_at, i.id))),
        }
        let empty = if !term.is_empty() || !part.is_empty() {
            "No matching reviews. Try another search or part."
        } else if current > 0 {
            "This folder is empty. Start a speaking part above or move reviews here."
        } else if total == 0 {
            "No speaking reviews yet."
        } else {
            "All reviews are in folders."
        };
        view! {
            {visible.is_empty().then(||view!{<p class="empty-state">{empty}</p>})}
            {visible.into_iter().map(|item|view!{<Row browser=browser states=states item=item/>}).collect_view()}
        }
    };
    view! {
        <div class="folder-browser">
            <aside>
                <div class="folder-heading">
                    <strong>"Folders"</strong>
                    <button class="link-button" disabled=move||desk.busy.get()
                        on:click=move|_|lib.open(Action::Create{upload:false})>"New folder"</button>
                </div>
                <select aria-label="View folder" disabled=move||desk.busy.get() on:change=move|e|browser.select(number(&e))>
                    {locations.clone().into_iter().map(|(id,name,n)|view!{
                        <option value=id.to_string() prop:selected=move||lib.current.get()==id>{format!("{name} ({n})")}</option>
                    }).collect_view()}
                </select>
                <div class="folder-rail">
                    {locations.into_iter().map(|(id,name,total)|view!{<Location browser=browser id=id name=name total=total/>}).collect_view()}
                </div>
            </aside>
            <div class="folder-results">
                <div class="folder-heading">
                    <h3>{move||lib.label(lib.current.get())}</h3>
                    {move||lib.folders.with(|fs|fs.iter().find(|f|f.id==lib.current.get()).cloned()).map(|f|{
                        let rename=f.clone();
                        view!{
                            <details class="folder-options" name="review-actions">
                                <summary aria-label="Folder actions">"•••"</summary>
                                <div>
                                    <button class="link-button" disabled=move||desk.busy.get() on:click=move|_|lib.open(Action::Rename(rename.clone()))>"Rename folder"</button>
                                    <button class="link-button" disabled=move||desk.busy.get() on:click=move|_|lib.open(Action::Remove(f.clone()))>"Delete folder"</button>
                                </div>
                            </details>
                        }
                    })}
                </div>
                <div class="folder-filters">
                    <input type="search" aria-label="Search reviews" placeholder="Search titles or folders"
                        prop:value=move||lib.search.get() on:input=move|e|{selected.set(vec![]);lib.search.set(event_target_value(&e));}/>
                    <select aria-label="Filter by speaking part" on:change=move|e|{selected.set(vec![]);lib.part.set(event_target_value(&e));}>
                        {["","1","2","3"].into_iter().map(|part|view!{
                            <option value=part prop:selected=move||lib.part.get()==part>{if part.is_empty(){"All parts".into()}else{format!("Part {part}")}}</option>
                        }).collect_view()}
                    </select>
                    <select aria-label="Sort reviews" on:change=move|e|lib.sort.set(event_target_value(&e))>
                        {[("new","Newest first"),("old","Oldest first"),("title","Exercise title")].into_iter().map(|(key,label)|view!{
                            <option value=key prop:selected=move||lib.sort.get()==key>{label}</option>
                        }).collect_view()}
                    </select>
                </div>
                <Show when=move||!selected.with(Vec::is_empty)>
                    <div class="course-actions folder-strip">
                        <span>{move||format!("{} selected",selected.with(Vec::len))}</span>
                        <button class="secondary-button" disabled=move||desk.busy.get()
                            on:click=move|_|lib.open(Action::Move(selected.get_untracked()))>"Move selected"</button>
                        <button class="link-button" on:click=move|_|selected.set(vec![])>"Clear selection"</button>
                    </div>
                </Show>
                <Show when=move||!lib.notice.with(String::is_empty)>
                    <div class="course-actions folder-strip" role="status">
                        <span>{move||lib.notice.get()}</span>
                        <Show when=move||!lib.undo.with(Vec::is_empty)>
                            <button class="link-button" disabled=move||desk.busy.get()
                                on:click=move|_|desk.organize(Request::put(&format!("{}/move",desk.url())),Some(json!(lib.undo.get_untracked())),"Move undone.".into(),vec![])>"Undo"</button>
                        </Show>
                        <button class="link-button" aria-label="Dismiss message" on:click=move|_|lib.clear_notice()>"×"</button>
                    </div>
                </Show>
                {rows}
            </div>
        </div>
    }
}

#[component]
fn Row(browser: Browser, states: HistoryStates, item: Item) -> impl IntoView {
    let desk = browser.desk;
    let lib = desk.library;
    let id = item.id;
    let place = item.placement();
    let selected = browser.selected;
    let folder = lib.label(place.destination);
    let checked = move || selected.with(|items| items.iter().any(|p| p.id == id));
    let drag = move |e: web_sys::DragEvent| {
        if desk.busy.get_untracked() {
            e.prevent_default();
            return;
        }
        if let Some(data) = e.data_transfer() {
            data.set_effect_allowed("move");
            let _ = data.set_data("application/x-speaking-review", "move");
        }
        let items = selected.get_untracked();
        browser.dragging.set(if items.iter().any(|p| p.id == id) {
            items
        } else {
            vec![place]
        });
    };
    view! {
        <article class="voice-row" class:chosen=checked>
            <div class="folder-select">
                <span draggable="true" title="Drag to a folder or Ungrouped" aria-hidden="true" on:dragstart=drag on:dragend=move|_|browser.cancel_drag()>"⠿"</span>
                <label>
                    <input type="checkbox" aria-label=format!("Select {} · {}",item.title,item.label()) prop:checked=checked
                        on:change=move|e|selected.update(|items|{
                            items.retain(|p|p.id!=id);
                            if event_target_checked(&e){items.push(place);}
                        })/>
                </label>
            </div>
            <div class="folder-info">
                <ReviewSummary item=item.clone() states=states/>
                {(lib.current.get_untracked()==ALL).then(||view!{<small>{folder}</small>})}
            </div>
            <div class="course-actions">
                <button class="secondary-button" disabled=move||desk.busy.get() on:click=move|_|desk.load(Some(id),None)>"Open review"</button>
                <button class="link-button" disabled=move||desk.busy.get() on:click=move|_|lib.open(Action::Move(vec![place]))>"Move"</button>
                {item.version.map(|version|view!{
                    <details class="folder-options" name="review-actions">
                        <summary aria-label="More review actions">"•••"</summary>
                        <div><DeleteReview desk=desk item=item version=version/></div>
                    </details>
                })}
            </div>
        </article>
    }
}
