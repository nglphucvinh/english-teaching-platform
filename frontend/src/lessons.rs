use super::*;
use accounts::{Api, Payload};
use gloo_net::http::RequestBuilder;
use leptos::wasm_bindgen::JsCast;
use serde_json::json;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, HtmlAnchorElement, HtmlInputElement, Url};

#[derive(Clone, Debug, Deserialize, Default)]
pub(super) struct Lesson {
    id: i64,
    version: i64,
    status: String,
    pub lesson_number: i32,
    pub title: String,
    pub objectives: String,
    pub instructions: String,
    pub materials: Vec<Material>,
    #[serde(default)]
    pub resources: Vec<library::Attached>,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct Material {
    pub(super) id: i64,
    filename: String,
    size_bytes: u64,
}

pub(super) async fn file_blob(
    api: Api,
    id: i64,
    assignment_course: Option<i64>,
) -> Result<Blob, &'static str> {
    let path = match assignment_course {
        Some(course) => format!("/api/courses/{course}/assignment-files/{id}"),
        None => format!("/api/materials/{id}"),
    };
    let request = Request::get(&format!("{API_BASE_URL}{path}"));
    let response: web_sys::Response = api.fetch(request, None).await?.into();
    let failed = |_| "Download failed. Please try again.";
    let blob: Blob = JsFuture::from(response.blob().map_err(failed)?)
        .await
        .map_err(failed)?
        .unchecked_into();
    Ok(blob)
}

async fn download(
    api: Api,
    id: i64,
    filename: &str,
    assignment_course: Option<i64>,
) -> Result<(), &'static str> {
    let blob = file_blob(api, id, assignment_course).await?;
    let failed = |_| "Download failed. Please try again.";
    let link: HtmlAnchorElement = document()
        .create_element("a")
        .map_err(failed)?
        .unchecked_into();
    let url = Url::create_object_url_with_blob(&blob).map_err(failed)?;
    link.set_href(&url);
    link.set_download(filename);
    link.click();
    spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(30_000).await;
        let _ = Url::revoke_object_url(&url);
    });
    Ok(())
}

#[component]
pub(super) fn Download(
    api: Api,
    file: Material,
    #[prop(optional)] assignment_course: Option<i64>,
) -> impl IntoView {
    let busy = RwSignal::new(false);
    let error = RwSignal::new("");
    let size = match file.size_bytes {
        n @ 0..1024 => format!("{n} bytes"),
        n @ 1024..1048576 => format!("{:.1} KiB", n as f64 / 1024.0),
        n => format!("{:.1} MiB", n as f64 / 1048576.0),
    };
    let label = format!("{} · {size}", file.filename);
    let start = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set("");
        let name = file.filename.clone();
        spawn_local(async move {
            let result = download(api, file.id, &name, assignment_course).await;
            if !busy.is_disposed() {
                busy.set(false);
                if let Err(message) = result {
                    error.set(message);
                }
            }
        });
    };
    view! {
        <div class="lesson-file">
            <button type="button" class="link-button" on:click=start disabled=move ||busy.get()>
                {move || if busy.get() {"Downloading… "} else {"↓ "}}{label}
            </button>
            <Show when=move ||!error.get().is_empty()><p role="alert" class="error-message">{move ||error.get()}</p></Show>
        </div>
    }
}

#[derive(Clone, Copy)]
struct Panel {
    api: Api,
    course: i64,
    lessons: RwSignal<Option<Vec<Lesson>>>,
    editor: RwSignal<Option<Lesson>>,
    busy: RwSignal<bool>,
    error: RwSignal<&'static str>,
    notice: RwSignal<&'static str>,
}

impl Panel {
    fn url(self) -> String {
        format!("{API_BASE_URL}/api/teacher/courses/{}/lessons", self.course)
    }
    fn load(self) {
        self.send(Request::get(&self.url()), None, "");
    }
    fn edit(self, lesson: Lesson) {
        self.notice.set("");
        self.error.set("");
        self.editor.set(Some(lesson));
    }
    fn send(self, request: RequestBuilder, data: Option<Payload>, message: &'static str) {
        self.run("Loading lessons…", message, async move {
            self.api
                .fetch(request, data)
                .await?
                .json::<Vec<Lesson>>()
                .await
                .map_err(|_| "Could not read the lesson list.")
        });
    }

    fn run(
        self,
        loading: &'static str,
        message: &'static str,
        work: impl Future<Output = Result<Vec<Lesson>, &'static str>> + 'static,
    ) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set("");
        self.notice.set(loading);
        spawn_local(async move {
            let result = work.await;
            if self.busy.is_disposed() {
                return;
            }
            self.busy.set(false);
            match result {
                Ok(items) => {
                    self.editor.set(None);
                    self.lessons.set(Some(items));
                    self.notice.set(message);
                }
                Err(e) => {
                    self.error.set(e);
                    self.notice.set("");
                }
            }
        });
    }
}

#[component]
pub(super) fn LessonPanel(api: Api, course: i64, editable: bool) -> impl IntoView {
    let panel=Panel{
        api:api.with_conflict("The course or lesson changed, or this filename is in use. Check the name or refresh lessons."),
        course,lessons:RwSignal::new(None),editor:RwSignal::new(None),busy:RwSignal::new(false),
        error:RwSignal::new(""),notice:RwSignal::new(""),
    };
    panel.load();
    let disabled = move || panel.busy.get() || panel.editor.with(Option::is_some);
    view! {
        <section class="lesson-panel">
            <div class="section-heading">
                <h3>"Lessons"</h3>
                <button class="link-button" disabled=disabled on:click=move |_|panel.load()>"Refresh lessons"</button>
            </div>
            <Show when=move || !panel.notice.get().is_empty()>
                <p class="success-message" role="status">{move ||panel.notice.get()}</p>
            </Show>
            <Show when=move || !panel.error.get().is_empty()>
                <p class="error-message" role="alert">{move ||panel.error.get()}</p>
            </Show>
            {move || panel.editor.get().map(|lesson|view!{<LessonEditor panel=panel lesson=lesson/>})}
            <div hidden=move ||panel.editor.with(Option::is_some)>
                <Show when=move || editable && panel.lessons.with(Option::is_some)>
                    <button class="secondary-button" disabled=disabled on:click=move |_|panel.edit(Lesson::default())>"New lesson"</button>
                </Show>
                {move || panel.lessons.get().map(|items|{
                    let ids=items.iter().map(|l|l.id).collect::<Vec<_>>();
                    view!{
                        {items.is_empty().then(||view!{<p>"No lessons yet."</p>})}
                        {items.into_iter().enumerate().map(|(i,lesson)|{
                            let up=i.checked_sub(1).map(|n|ids[n]);
                            let down=ids.get(i+1).copied();
                            view!{ <LessonCard lesson=lesson panel=panel editable=editable up=up down=down /> }
                        }).collect_view()}
                    }
                })}
            </div>
        </section>
    }
}

#[component]
fn LessonEditor(panel: Panel, lesson: Lesson) -> impl IntoView {
    let id = lesson.id;
    // Keep this key for retries until the editor closes.
    let creation_key = window().crypto().ok().map(|crypto| crypto.random_uuid());
    let title = RwSignal::new(lesson.title);
    let objectives = RwSignal::new(lesson.objectives);
    let instructions = RwSignal::new(lesson.instructions);
    let submit = move |e: SubmitEvent| {
        e.prevent_default();
        if title.get_untracked().trim().is_empty() {
            panel.error.set("Enter a lesson title.");
            return;
        }
        let fields = json!({"title":title.get_untracked(),"objectives":objectives.get_untracked(),"instructions":instructions.get_untracked()});
        if id == 0 {
            let Some(key) = creation_key.as_deref() else {
                panel
                    .error
                    .set("Cannot create a lesson. Use a secure browser connection.");
                return;
            };
            panel.send(
                Request::post(&panel.url()).header("Idempotency-Key", key),
                Some(Payload::Json(fields)),
                "Draft created. Attach materials before publishing.",
            );
        } else {
            let data = json!({"action":"edit","version":lesson.version,"fields":fields});
            panel.send(
                Request::patch(&format!("{}/{id}", panel.url())),
                Some(Payload::Json(data)),
                "Changes saved.",
            );
        }
    };
    view! {
        <form on:submit=submit>
            <fieldset class="account-form" disabled=move ||panel.busy.get()>
                <label>"Lesson title"<input required maxlength="200" prop:value=move ||title.get() on:input=move |e|title.set(event_target_value(&e))/></label>
                <label>"Objectives"<textarea rows="2" maxlength="4000" prop:value=move ||objectives.get() on:input=move |e|objectives.set(event_target_value(&e))></textarea></label>
                <label>"Instructions"<textarea rows="4" maxlength="20000" prop:value=move ||instructions.get() on:input=move |e|instructions.set(event_target_value(&e))></textarea></label>
                <div class="course-actions">
                    <button class="primary-button" type="submit">{if id==0 {"Create draft lesson"}else{"Save lesson"}}</button>
                    <button class="secondary-button" type="button" on:click=move |_|{panel.editor.set(None);panel.error.set("");}>"Cancel"</button>
                </div>
            </fieldset>
        </form>
    }
}

#[component]
fn LessonCard(
    panel: Panel,
    lesson: Lesson,
    editable: bool,
    up: Option<i64>,
    down: Option<i64>,
) -> impl IntoView {
    let id = lesson.id;
    let version = lesson.version;
    let draft = lesson.status == "draft";
    let change = move |action: &str, neighbor: Option<i64>, notice| {
        let mut data = json!({"action":action,"version":version});
        if let Some(n) = neighbor {
            data["neighbor"] = json!(n);
        }
        panel.send(
            Request::patch(&format!("{}/{id}", panel.url())),
            Some(Payload::Json(data)),
            notice,
        );
    };
    let busy = move || panel.busy.get();
    let edit = lesson.clone();
    view! {
        <article class="lesson-row">
            <div class="course-item-topline">
                <h4>{format!("{}. {}",lesson.lesson_number,lesson.title)}</h4>
                <span class="course-status" data-status=lesson.status.clone()>{lesson.status.clone()}</span>
            </div>
            <div class="lesson-content">
                <p>{lesson.objectives}</p><p>{lesson.instructions}</p>
                {lesson.resources.into_iter().map(|resource|{
                    let item=resource.id;
                    view!{
                        <library::Material data=resource />
                        {(editable && draft).then(||view!{
                            <button class="link-button" disabled=busy on:click=move|_|panel.send(
                                Request::patch(&format!("{}/{id}",panel.url())),Some(Payload::Json(json!({"action":"detach","version":version,"item":item}))),"Resource removed.")>"Remove resource"</button>
                        })}
                    }
                }).collect_view()}
                {lesson.materials.into_iter().map(|file|{
                    let mid=file.id;
                    let confirm=RwSignal::new(false);
                    let remove=move |_|{
                        let url=format!("{}/{id}/materials/{mid}?version={version}",panel.url());
                        panel.send(Request::delete(&url),None,"Attachment removed.");
                    };
                    view!{
                        <div class="attachment-row">
                            <Download api=panel.api file=file />
                            { (editable && draft).then(||view!{
                                <Show when=move || !confirm.get()>
                                    <button class="link-button archive" disabled=busy on:click=move |_|confirm.set(true)>"Remove file"</button>
                                </Show>
                                <Show when=move ||confirm.get()>
                                    <button class="confirm-button" disabled=busy on:click=remove>"Confirm removal"</button>
                                    <button class="secondary-button" disabled=busy on:click=move |_|confirm.set(false)>"Cancel"</button>
                                </Show>
                            })}
                        </div>
                    }
                }).collect_view()}
            </div>
            {(editable && draft).then(||view!{
                <library::Picker api=panel.api question=false busy=Signal::derive(busy)
                    choose=Callback::new(move|entry:library::Entry|panel.send(
                        Request::patch(&format!("{}/{id}",panel.url())),
                        Some(Payload::Json(json!({"action":"attach","version":version,"item":entry.id,"revision":entry.version}))),
                        "Resource attached to this draft.")) />
            })}
            {(editable && draft).then(||view!{<Upload panel=panel id=id version=version/>})}
            {editable.then(||view!{
                <div class="course-actions">
                    {draft.then(||view!{
                        <button class="secondary-button" disabled=busy on:click=move |_|panel.edit(edit.clone())>"Edit lesson"</button>
                    })}
                    <button class=if draft {"primary-button"}else{"secondary-button"} disabled=busy on:click=move |_| {
                        if draft {change("publish",None,"Lesson published.");}
                        else {change("unpublish",None,"Lesson returned to draft. Students can no longer open its files.");}
                    }>{if draft {"Publish lesson"}else{"Return to draft"}}</button>
                    {up.map(|n|view!{<button class="link-button" disabled=busy on:click=move |_|change("move",Some(n),"Lesson moved up.")>"Move up"</button>})}
                    {down.map(|n|view!{<button class="link-button" disabled=busy on:click=move |_|change("move",Some(n),"Lesson moved down.")>"Move down"</button>})}
                </div>
            })}
        </article>
    }
}

#[derive(Deserialize)]
struct UploadPlan {
    key: String,
    part_size: usize,
    urls: Vec<String>,
}

async fn attach(
    panel: Panel,
    id: i64,
    version: i64,
    file: web_sys::File,
) -> Result<Vec<Lesson>, &'static str> {
    let lesson = format!("{}/{id}", panel.url());
    let start = format!("{lesson}/uploads");
    let size = file.size() as usize;
    let plan: Option<UploadPlan> = panel
        .api
        .send(
            Request::post(&start),
            Some(json!({"filename":file.name(),"version":version,"size":size})),
        )
        .await?;
    let Some(plan) = plan else {
        let request = Request::post(&format!("{lesson}/materials"))
            .query([("version", version.to_string())])
            .header(
                "X-Material-Name",
                &percent_encoding::utf8_percent_encode(
                    &file.name(),
                    percent_encoding::NON_ALPHANUMERIC,
                )
                .to_string(),
            );
        return panel
            .api
            .fetch(request, Some(Payload::File(file)))
            .await?
            .json()
            .await
            .map_err(|_| "Could not read the lesson list.");
    };
    let mut etags = Vec::with_capacity(plan.urls.len());
    for (index, url) in plan.urls.iter().enumerate() {
        if panel.busy.is_disposed() {
            return Err("Upload cancelled.");
        }
        let offset = index * plan.part_size;
        let chunk = file
            .slice_with_f64_and_f64(offset as f64, (offset + plan.part_size).min(size) as f64)
            .map_err(|_| "Could not read this file.")?;
        etags.push(put_part(url, chunk).await?);
    }
    if panel.busy.is_disposed() {
        return Err("Upload cancelled.");
    }
    panel.notice.set("Checking the uploaded file…");
    panel
        .api
        .send(
            Request::post(&format!("{start}/complete")),
            Some(json!({"key":plan.key,"etags":etags})),
        )
        .await
}

// Never send the platform authorization header to the storage provider.
async fn put_part(url: &str, chunk: Blob) -> Result<String, &'static str> {
    for retry in [0, 500, 1500] {
        if retry > 0 {
            gloo_timers::future::TimeoutFuture::new(retry).await;
        }
        let result = Request::put(url)
            .body(chunk.clone())
            .map_err(|_| "Could not read this file.")?
            .send()
            .await;
        match result {
            Ok(response) if response.ok() => {
                return response
                    .headers()
                    .get("ETag")
                    .ok_or("Storage did not expose the upload receipt. Check bucket CORS.");
            }
            Ok(response) if response.status() < 500 && !matches!(response.status(), 408 | 429) => {
                break;
            }
            _ => continue,
        }
    }
    Err("The storage upload was interrupted or expired. Attach the file again.")
}

#[component]
fn Upload(panel: Panel, id: i64, version: i64) -> impl IntoView {
    let input = NodeRef::<leptos::html::Input>::new();
    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        let Some(file) = input
            .get_untracked()
            .and_then(|el: HtmlInputElement| el.files())
            .and_then(|f| f.get(0))
        else {
            return;
        };
        if file.size() > 200.0 * 1024.0 * 1024.0 || file.size() == 0.0 {
            panel
                .error
                .set("Choose a non-empty file no larger than 200 MiB.");
            return;
        }
        panel.run(
            "Uploading file…",
            "File attached.",
            attach(panel, id, version, file),
        );
    };
    view! {
        <form class="attachment-form" on:submit=submit>
            <label>"PPTX or PDF · up to 200 MiB"
                <input node_ref=input type="file" accept=".pdf,.pptx" required disabled=move ||panel.busy.get()/>
            </label>
            <button class="secondary-button" type="submit" disabled=move ||panel.busy.get()>"Attach file"</button>
        </form>
    }
}
