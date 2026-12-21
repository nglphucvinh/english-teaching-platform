use super::*;
use accounts::Api;
use serde_json::json;

const STATUSES: &[(&str, &str)] = &[
    ("unmarked", "Unmarked"),
    ("present", "Present"),
    ("late", "Late"),
    ("absent", "Absent"),
    ("excused", "Excused absence"),
    ("cancelled_by_student", "Cancelled by student"),
    ("cancelled_by_teacher", "Cancelled by teacher"),
];

pub(super) fn label(status: &str) -> &str {
    STATUSES
        .iter()
        .find(|(key, _)| *key == status)
        .map_or(status, |(_, text)| text)
}

#[derive(Clone, Deserialize)]
struct Register {
    version: i64,
    cancelled: bool,
    students: Vec<Member>,
}

#[derive(Clone, Deserialize)]
struct Member {
    student_id: i64,
    name: String,
    enrollment_version: i64,
    status: Option<String>,
}

#[component]
pub(super) fn Attendance(api: Api, id: i64) -> impl IntoView {
    let api = api.with_conflict(
        "This register or its enrollment changed. Reload attendance before editing.",
    );
    let data = RwSignal::new(None::<Register>);
    let busy = RwSignal::new(false);
    let error = RwSignal::new("");
    let notice = RwSignal::new("");
    let request = Callback::new(move |changes: Option<serde_json::Value>| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set("");
        notice.set("");
        spawn_local(async move {
            let url = format!("{API_BASE_URL}/api/calendar/{id}/attendance");
            if let Some(payload) = changes {
                let saved = api.send::<i64>(Request::patch(&url), Some(payload)).await;
                if busy.is_disposed() {
                    return;
                }
                if let Err(message) = saved {
                    error.set(message);
                    busy.set(false);
                    return;
                }
                notice.set("Attendance saved.");
            }
            let response = api.send(Request::get(&url), None).await;
            if busy.is_disposed() {
                return;
            }
            match response {
                Ok(register) => data.set(Some(register)),
                Err(message) => {
                    data.set(None);
                    error.set(message);
                }
            }
            busy.set(false);
        });
    });
    request.run(None);
    view! {
        <section class="register">
            <div class="section-heading">
                <strong>"Attendance"</strong>
                <button class="link-button" disabled=move||busy.get() on:click=move|_|request.run(None)>"Reload attendance"</button>
            </div>
            {move||data.get().map(|register|{
                let empty=register.students.is_empty();
                let original=register.students.clone();
                let edits=RwSignal::new(register.students.iter().map(|s|s.status.clone().unwrap_or_else(||"unmarked".into())).collect::<Vec<_>>());
                let save=move|e:SubmitEvent|{
                    e.prevent_default();
                    let entries=edits.with_untracked(|values|original.iter().zip(values)
                        .filter(|(member,value)|member.status.as_deref().unwrap_or("unmarked")!=value.as_str())
                        .map(|(member,value)|json!({"student_id":member.student_id,"enrollment_version":member.enrollment_version,"status":value}))
                        .collect::<Vec<_>>());
                    if entries.is_empty(){notice.set("No changes to save.");return}
                    request.run(Some(json!({"version":register.version,"entries":entries})));
                };
                view!{
                    <form class="account-form" on:submit=save>
                        {empty.then(||view!{<p>"No active students for this event."</p>})}
                        {register.students.into_iter().enumerate().map(|(index,student)|view!{
                            <label>{student.name}
                                <select disabled=move||busy.get() on:change=move|e|{
                                    notice.set("");edits.update(|v|v[index]=event_target_value(&e));
                                }>
                                    {STATUSES.iter().filter(|(key,_)|match *key{
                                        "unmarked"|"cancelled_by_student"=>true,
                                        "cancelled_by_teacher"=>register.cancelled,
                                        _=>!register.cancelled,
                                    }).map(|&(value,name)|view!{
                                        <option value=value prop:selected=edits.with_untracked(|v|v[index]==value)>{name}</option>
                                    }).collect_view()}
                                </select>
                            </label>
                        }).collect_view()}
                        {(!empty).then(||view!{
                            <button class="primary-button" disabled=move||busy.get()>"Save attendance"</button>
                        })}
                    </form>
                }
            })}
            <Show when=move||busy.get()><p role="status">"Updating attendance…"</p></Show>
            <Show when=move||!notice.get().is_empty()><p class="success-message" role="status">{move||notice.get()}</p></Show>
            <Show when=move||!error.get().is_empty()><p class="error-message" role="alert">{move||error.get()}</p></Show>
        </section>
    }
}
