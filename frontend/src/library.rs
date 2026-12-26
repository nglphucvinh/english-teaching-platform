use super::*;
use accounts::Api;
use assessments::{Question, QuestionEditor, QuestionPreview, SKILLS};
use serde_json::json;

const MATERIALS: &[(&str, &str)] = &[
    ("passage", "Passage"),
    ("document", "Document"),
    ("audio", "Audio"),
    ("image", "Image"),
    ("video", "Video"),
    ("link", "Link"),
    ("model", "Model answer"),
];
const FORMATS: &[(&str, &str)] = &[
    ("choice", "Multiple choice"),
    ("short", "Short answer"),
    ("manual", "Teacher rubric"),
];

fn label(value: &str) -> &str {
    MATERIALS
        .iter()
        .chain(FORMATS)
        .chain(SKILLS)
        .find(|(k, _)| *k == value)
        .map_or(value, |(_, name)| name)
}

fn url() -> String {
    format!("{API_BASE_URL}/api/teacher/library")
}

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
struct Resource {
    kind: String,
    text: String,
    url: String,
}

#[derive(Clone, Deserialize, Serialize, Default)]
pub(super) struct Content {
    title: String,
    topic: String,
    level: String,
    tags: String,
    source: String,
    rights: String,
    license: String,
    pub question: Option<Question>,
    resource: Option<Resource>,
}

#[derive(Clone, Deserialize, Default)]
pub(super) struct Entry {
    pub id: i64,
    pub version: i64,
    published: bool,
    pub content: Content,
}

impl Content {
    pub fn passage(&self) -> Option<String> {
        let r = self.resource.as_ref()?;
        (matches!(r.kind.as_str(), "document" | "passage") && !r.text.trim().is_empty())
            .then(|| format!("{}\n\n{}\n\nSource · {}", self.title, r.text, self.source))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct Attached {
    pub id: i64,
    version: i64,
    title: String,
    source: String,
    resource: Resource,
}

#[component]
pub(super) fn Material(data: Attached) -> impl IntoView {
    let resource = data.resource;
    view! {
        <div class="resource-copy">
            <small>{format!("{} · Version {}",label(&resource.kind),data.version)}</small>
            <strong>{data.title}</strong>
            {(!resource.text.is_empty()).then(||view!{<p>{resource.text}</p>})}
            {(!resource.url.is_empty()).then(||view!{
                <a target="_blank" rel="noopener noreferrer" href=resource.url.clone()>{format!("Open {} ↗",resource.url)}</a>
            })}
            <small>{format!("Source · {}",data.source)}</small>
        </div>
    }
}

#[component]
pub(super) fn Hub(api: Api, children: ChildrenFn) -> impl IntoView {
    let tab = RwSignal::new(0);
    view! {
        <div class="teaching">
            <h1>"Teaching resources"</h1>
            <div class="bank-tabs" role="group" aria-label="Teaching resources">
                {["Question bank","Materials","Curricula"].into_iter().enumerate().map(|(i,name)|view!{
                    <button aria-pressed=move||(tab.get()==i).to_string() on:click=move|_|tab.set(i)>{name}</button>
                }).collect_view()}
            </div>
            {[true,false].into_iter().enumerate().map(|(i,question)|view!{
                <workspace::Tool visible=Signal::derive(move||tab.get()==i)>
                    <section class="card"><Browser api=api question=question /></section>
                </workspace::Tool>
            }).collect_view()}
            <workspace::Tool visible=Signal::derive(move||tab.get()==2)>{children()}</workspace::Tool>
        </div>
    }
}

#[component]
pub(super) fn Picker(
    api: Api,
    question: bool,
    busy: Signal<bool>,
    choose: Callback<Entry>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    view! {
        <div class="bank-picker">
            <button type="button" class="secondary-button" disabled=move||busy.get() aria-expanded=move||open.get().to_string()
                on:click=move|_|open.update(|v|*v = !*v)>
                {move||if open.get(){"Close library"}else if question{"Add from question bank"}else{"Attach from library"}}
            </button>
            <Show when=move||open.get()>
                <Browser api=api question=question choose=Callback::new(move|entry|{
                    if !busy.get_untracked(){choose.run(entry);open.set(false);}
                }) />
            </Show>
        </div>
    }
}

#[derive(Clone, Deserialize)]
struct Summary {
    id: i64,
    version: i64,
    title: String,
    topic: String,
    level: String,
    published: bool,
    skill: Option<String>,
    format: String,
}

#[derive(Clone, Default)]
struct Filters {
    query: String,
    skill: String,
    format: String,
    level: String,
    topic: String,
    state: String,
}

#[derive(Clone, Copy)]
struct Bank {
    api: Api,
    question: bool,
    picker: bool,
    filters: RwSignal<Filters>,
    applied: RwSignal<Filters>,
    list: RwSignal<Vec<Summary>>,
    more: RwSignal<bool>,
    busy: RwSignal<bool>,
    preview: RwSignal<Option<(Entry, i64)>>,
    edit: RwSignal<Option<Entry>>,
    notice: RwSignal<&'static str>,
    error: RwSignal<&'static str>,
}

impl Bank {
    fn search(self, more: bool) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set("");
        self.preview.set(None);
        let f = if more {
            self.applied.get_untracked()
        } else {
            self.filters.get_untracked()
        };
        let mut req = Request::get(&url()).query([
            (
                "kind",
                if self.question {
                    "question"
                } else {
                    "resource"
                },
            ),
            ("query", &f.query),
            ("format", &f.format),
            ("skill", &f.skill),
            ("level", &f.level),
            ("topic", &f.topic),
        ]);
        if self.picker || !f.state.is_empty() {
            req = req.query([(
                "published",
                if self.picker {
                    "true"
                } else {
                    f.state.as_str()
                },
            )]);
        }
        if more && let Some(id) = self.list.with_untracked(|rows| rows.last().map(|r| r.id)) {
            req = req.query([("before", id.to_string())]);
        }
        spawn_local(async move {
            let result = self.api.send::<Vec<Summary>>(req, None).await;
            if self.busy.is_disposed() {
                return;
            }
            self.busy.set(false);
            match result {
                Ok(mut rows) => {
                    self.applied.set(f);
                    self.more.set(rows.len() > 20);
                    rows.truncate(20);
                    if more {
                        self.list.update(|v| v.extend(rows))
                    } else {
                        self.list.set(rows)
                    }
                }
                Err(message) => self.error.set(message),
            }
        });
    }

    fn show(self, id: i64, version: i64, current: i64) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set("");
        self.notice.set("");
        spawn_local(async move {
            let req = Request::get(&format!("{}/{id}?version={version}", url()));
            let response = self.api.send::<Entry>(req, None).await;
            if self.busy.is_disposed() {
                return;
            }
            self.busy.set(false);
            match response {
                Ok(entry) => self.preview.set(Some((entry, current))),
                Err(e) => self.error.set(e),
            }
        });
    }
}

#[component]
fn Browser(
    api: Api,
    question: bool,
    #[prop(optional)] choose: Option<Callback<Entry>>,
) -> impl IntoView {
    let picker = choose.is_some();
    let bank = Bank {
        api: api
            .with_conflict("This item changed. Refresh the list before editing again.")
            .with_validation("Check the content, source, usage rights and any HTTPS link."),
        question,
        picker,
        filters: RwSignal::new(Filters::default()),
        applied: RwSignal::new(Filters::default()),
        list: RwSignal::new(vec![]),
        more: RwSignal::new(false),
        busy: RwSignal::new(false),
        preview: RwSignal::new(None),
        edit: RwSignal::new(None),
        notice: RwSignal::new(""),
        error: RwSignal::new(""),
    };
    bank.search(false);
    let f = bank.filters;
    let busy = move || bank.busy.get();
    let create = move |_| {
        bank.notice.set("");
        bank.error.set("");
        bank.edit.set(Some(Entry {
            content: Content {
                question: question.then(Question::default),
                resource: (!question).then(|| Resource {
                    kind: "passage".into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        }));
    };
    view! {
        <div class="bank assessments">
            <p role="status">{move||if busy(){"Loading…"}else{bank.notice.get()}}</p>
            <p role="alert" class="error-message">{move||bank.error.get()}</p>
            <div hidden=move||bank.edit.with(Option::is_some)||bank.preview.with(Option::is_some)>
                <div class="library-heading">
                    <div><h2>{if question{"Question bank"}else{"Teaching materials"}}</h2>
                    <small>{if picker{"Choose a published version to preview."}else{"Only you can browse this library. Publishing makes an item available for reuse."}}</small></div>
                    {(!picker).then(||view!{
                        <button type="button" class="primary-button" disabled=busy on:click=create>{if question{"New question"}else{"New resource"}}</button>
                    })}
                </div>
                <form class="account-form bank-filters" on:submit=move|e:SubmitEvent|{e.prevent_default();bank.notice.set("");bank.search(false);}>
                    <label class="bank-query">"Search library"<input type="search" maxlength="250" placeholder="Title, tag, source or text" on:input=move|e|f.update(|s|s.query=event_target_value(&e)) /></label>
                    {question.then(||view!{<label>"Skill"<select on:change=move|e|f.update(|s|s.skill=event_target_value(&e))>
                        <option value="">"All skills"</option>
                        {SKILLS.iter().map(|&(v,name)|view!{<option value=v>{name}</option>}).collect_view()}
                    </select></label>})}
                    <label>{if question{"Question type"}else{"Resource type"}}<select on:change=move|e|f.update(|s|s.format=event_target_value(&e))>
                        <option value="">"All types"</option>
                        {(if question{FORMATS}else{MATERIALS}).iter().map(|&(v,name)|view!{<option value=v>{name}</option>}).collect_view()}
                    </select></label>
                    <label>"Level"<input maxlength="50" placeholder="Any level" on:input=move|e|f.update(|s|s.level=event_target_value(&e)) /></label>
                    <label>"Topic"<input maxlength="120" placeholder="Any topic" on:input=move|e|f.update(|s|s.topic=event_target_value(&e)) /></label>
                    {(!picker).then(||view!{<label>"Status"<select on:change=move|e|f.update(|s|s.state=event_target_value(&e))>
                        <option value="">"All statuses"</option><option value="false">"Draft"</option><option value="true">"Published"</option>
                    </select></label>})}
                    <button class="secondary-button" disabled=busy>"Search"</button>
                </form>
                {move||bank.list.get().into_iter().map(|row|{
                    let meta=format!("{} · {}{} · {} · Version {}",
                        row.level,row.skill.as_deref().map(|s|format!("{} · ",label(s))).unwrap_or_default(),
                        label(&row.format),row.topic,row.version);
                    view!{<button class="exam-row bank-row" type="button" disabled=busy on:click=move|_|bank.show(row.id,row.version,row.version)>
                        <strong>{row.title}</strong>
                        <span class="course-status" data-status=if row.published{"published"}else{"draft"}>{if row.published{"Published"}else{"Draft"}}</span>
                        <span>{meta}</span>
                    </button>}
                }).collect_view()}
                <Show when=move||!busy()&&bank.error.get().is_empty()&&bank.list.with(Vec::is_empty)>
                    <p class="empty-state">{if picker{"No published items match. Publish one in Resources or change your filters."}else{"No items found. Create an item or try a broader search."}}</p>
                </Show>
                <button type="button" class="link-button" hidden=move||!bank.more.get() disabled=busy on:click=move|_|bank.search(true)>"Load more"</button>
            </div>
            {move||bank.preview.get().map(|(entry,current)|view!{<Preview bank=bank entry=entry current=current choose=choose />})}
            {move||bank.edit.get().map(|entry|view!{<Edit bank=bank entry=entry />})}
        </div>
    }
}

#[component]
fn Preview(
    bank: Bank,
    entry: Entry,
    current: i64,
    choose: Option<Callback<Entry>>,
) -> impl IntoView {
    let id = entry.id;
    let version = entry.version;
    let data = entry.content.clone();
    let published = entry.published;
    let busy = move || bank.busy.get();
    let select = move |_| {
        if let Some(callback) = choose {
            callback.run(entry.clone())
        } else {
            bank.preview.set(None);
            bank.edit.set(Some(entry.clone()));
        }
    };
    view! {
        <button type="button" class="link-button" disabled=busy on:click=move|_|bank.preview.set(None)>"← Back to results"</button>
        <div class="exam-card">
            <small>{format!("{} · {} · Version {version} of {current} · {}",data.level,data.topic,if published{"Published"}else{"Draft"})}</small>
            {bank.question.then(||view!{<h3>{data.title.clone()}</h3>})}
            {data.question.map(|q|view!{<QuestionPreview q=q />})}
            {data.resource.map(|resource|view!{<Material data=Attached{id,version,title:data.title,source:data.source.clone(),resource} />})}
            {bank.question.then(||view!{<small>{format!("Source · {}",data.source)}</small>})}
            <small>{format!("Usage rights · {} {}",data.rights,data.license)}</small>
            <small>{data.tags}</small>
        </div>
        <div class="course-actions">
            {(version==current && (!bank.picker || published)).then(||view!{
                <button class="primary-button" type="button" disabled=busy on:click=select>
                    {if !bank.picker{"Edit version"}else if bank.question{"Copy question"}else{"Attach resource"}}
                </button>
            })}
            {(!bank.picker && version>1).then(||view!{<button class="link-button" type="button" disabled=busy on:click=move|_|bank.show(id,version-1,current)>"Previous version"</button>})}
            {(version<current).then(||view!{<button class="link-button" type="button" disabled=busy on:click=move|_|bank.show(id,version+1,current)>"Next version"</button>})}
        </div>
    }
}

#[component]
fn Edit(bank: Bank, entry: Entry) -> impl IntoView {
    let key = window().crypto().ok().map(|crypto| crypto.random_uuid());
    let id = entry.id;
    let version = entry.version;
    let row = RwSignal::new(entry.content.question.clone().unwrap_or_default());
    let rows = RwSignal::new(vec![row]);
    let resource = RwSignal::new(entry.content.resource.clone().unwrap_or_default());
    let content = RwSignal::new(entry.content.clone());
    let initial = entry.content;
    let published = RwSignal::new(false);
    let licensed = move || content.with(|c| c.rights == "licensed");
    let needs_url =
        move || resource.with(|r| !matches!(r.kind.as_str(), "model" | "passage" | "document"));
    let save = move |event: SubmitEvent| {
        event.prevent_default();
        if bank.busy.get_untracked() {
            return;
        }
        let mut data = content.get_untracked();
        if bank.question {
            match assessments::prepare(row.get_untracked()) {
                Ok(q) => data.question = Some(q),
                Err(message) => {
                    bank.error.set(message);
                    return;
                }
            }
        } else {
            let mut r = resource.get_untracked();
            r.url = r.url.trim().to_owned();
            if r.url.is_empty() && r.text.trim().is_empty() {
                bank.error
                    .set("Enter resource text or a secure HTTPS link.");
                return;
            }
            data.resource = Some(r);
        }
        let request = if version > 0 {
            Request::put(&format!("{}/{id}", url()))
        } else if let Some(key) = &key {
            Request::post(&url()).header("Idempotency-Key", key)
        } else {
            bank.error.set("Use a secure browser connection to save.");
            return;
        };
        let release = published.get_untracked();
        let body = json!({"version":version,"published":release,"content":data});
        bank.busy.set(true);
        bank.error.set("");
        spawn_local(async move {
            let result = bank.api.send::<i64>(request, Some(body)).await;
            if bank.busy.is_disposed() {
                return;
            }
            bank.busy.set(false);
            match result {
                Ok(_) => {
                    bank.edit.set(None);
                    bank.notice.set(if release {
                        "Published for reuse."
                    } else {
                        "Private draft saved."
                    });
                    bank.search(false);
                }
                Err(e) => bank.error.set(e),
            }
        });
    };
    view! {
        <form class="account-form" on:submit=save>
            <fieldset class="account-form" disabled=move||bank.busy.get()>
                <h2>{if version>0 {format!("Edit version {version}")}else if bank.question{"New question".into()}else{"New resource".into()}}</h2>
                <label>"Library title"<input required maxlength="200" prop:value=initial.title on:input=move|e|content.update(|c|c.title=event_target_value(&e)) /></label>
                <div class="exam-fields">
                    <label>"Topic"<input required maxlength="120" prop:value=initial.topic on:input=move|e|content.update(|c|c.topic=event_target_value(&e)) /></label>
                    <label>"Level"<input required maxlength="50" placeholder="B1" prop:value=initial.level on:input=move|e|content.update(|c|c.level=event_target_value(&e)) /></label>
                </div>
                <label>"Tags (optional)"<input maxlength="250" prop:value=initial.tags on:input=move|e|content.update(|c|c.tags=event_target_value(&e)) /></label>
                {if bank.question{
                    view!{<QuestionEditor row=row rows=rows />}.into_any()
                }else{
                    view!{
                        <label>"Resource type"<select on:change=move|e|resource.update(|r|r.kind=event_target_value(&e))>
                            {MATERIALS.iter().map(|&(v,name)|view!{<option value=v selected=resource.with_untracked(|r|r.kind==v)>{name}</option>}).collect_view()}
                        </select></label>
                        <label>"Text or description"<textarea rows="7" maxlength="20000" prop:value=resource.with_untracked(|r|r.text.clone())
                            on:input=move|e|resource.update(|r|r.text=event_target_value(&e)) /></label>
                        <label>"HTTPS link"<input type="url" pattern="https://.+" maxlength="2048" required=needs_url placeholder="https://" prop:value=resource.with_untracked(|r|r.url.clone())
                            on:input=move|e|resource.update(|r|r.url=event_target_value(&e)) /></label>
                        <small>{move||if needs_url(){"Provide a stable HTTPS link that students can open."}else{"Enter text, a stable HTTPS link or both."}}</small>
                    }.into_any()
                }}
                <label>"Source or attribution"<input required maxlength="500" prop:value=initial.source on:input=move|e|content.update(|c|c.source=event_target_value(&e)) /></label>
                <label>"Usage rights"<select required on:change=move|e|content.update(|c|c.rights=event_target_value(&e))>
                    <option value="">"Choose rights"</option>
                    <option value="original" selected=initial.rights=="original">"My original work"</option>
                    <option value="licensed" selected=initial.rights=="licensed">"Licensed for classroom use"</option>
                </select></label>
                <label>"Licence or reuse conditions"<textarea maxlength="1000" required=licensed prop:value=initial.license on:input=move|e|content.update(|c|c.license=event_target_value(&e)) /></label>
                <small>"Use only original or licensed work. Exclude student data. Students see the source on attached materials. Licence notes stay private."</small>
                <label class="toggle"><input type="checkbox" on:change=move|e|published.set(event_target_checked(&e)) />"Publish this version for reuse"</label>
                <small>"Saving a draft removes the item from the picker. Existing papers and lessons keep their copies."</small>
                <div class="course-actions">
                    <button class="primary-button">{move||if published.get(){"Publish version"}else{"Save draft"}}</button>
                    <button type="button" class="secondary-button" on:click=move|_|{bank.error.set("");bank.edit.set(None);}>"Cancel"</button>
                </div>
            </fieldset>
        </form>
    }
}
