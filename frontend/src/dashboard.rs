use super::*;
use accounts::Api;
use js_sys::Date;
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Clone, Deserialize)]
struct Activity {
    course_id: i64,
    course: String,
    item: i64,
    title: String,
    assessment: bool,
    happened_at: Option<i64>,
    correction: bool,
    feedback: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct Work {
    course_id: i64,
    course: String,
    item: i64,
    title: String,
    student_id: i64,
    student: String,
    submission: Option<i64>,
    kind: String,
    skills: Vec<String>,
    happened_at: i64,
}

#[derive(Clone, Deserialize)]
struct Comment {
    id: i64,
    body: String,
}

#[derive(Default, Clone, Deserialize)]
#[serde(default)]
struct Data {
    activities: Vec<Activity>,
    work: Vec<Work>,
    comments: Vec<Comment>,
}

#[derive(Default, Clone)]
struct Filters {
    course: String,
    student: String,
    skill: String,
    date: String,
}

impl Filters {
    fn matches(&self, row: &Work) -> bool {
        row.submission.is_some()
            && (self.course.is_empty() || self.course == row.course_id.to_string())
            && (self.student.is_empty() || self.student == row.student_id.to_string())
            && (self.skill.is_empty() || row.skills.contains(&self.skill))
            && (self.date.is_empty() || self.date == calendar::iso(row.happened_at))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Target {
    course: i64,
    pub item: i64,
    assessment: bool,
    pub submission: Option<i64>,
    pub student_id: Option<i64>,
}

impl Target {
    fn section(self) -> &'static str {
        if self.assessment {
            "Assessments"
        } else {
            "Assignments"
        }
    }
}

impl Work {
    fn target(&self) -> Target {
        Target {
            course: self.course_id,
            item: self.item,
            assessment: self.kind == "Assessment",
            submission: self.submission,
            student_id: Some(self.student_id),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Board {
    api: Api,
    teacher: bool,
    nav: Navigation,
    open: Callback<(i64, &'static str)>,
    data: RwSignal<Data>,
    request: RwSignal<u64>,
    loading: RwSignal<bool>,
    error: RwSignal<&'static str>,
    filters: RwSignal<Filters>,
    queue: Memo<Vec<Work>>,
    link: RwSignal<Option<Target>>,
}

impl Board {
    pub fn new(
        api: Api,
        teacher: bool,
        nav: Navigation,
        open: Callback<(i64, &'static str)>,
    ) -> Self {
        let data = RwSignal::new(Data::default());
        let filters = RwSignal::new(Filters::default());
        let queue = Memo::new(move |_| {
            filters
                .with(|f| data.with(|d| d.work.iter().filter(|w| f.matches(w)).cloned().collect()))
        });
        let board = Self {
            api,
            teacher,
            nav,
            open,
            data,
            filters,
            queue,
            request: RwSignal::new(0),
            loading: RwSignal::new(true),
            error: RwSignal::new(""),
            link: RwSignal::new(None),
        };
        Effect::new(move |_| {
            if matches!(nav.page.get(), Page::Courses | Page::Grading) {
                board.refresh();
            }
        });
        board
    }

    pub fn refresh(self) {
        let request = self.request.get_untracked().wrapping_add(1);
        self.request.set(request);
        self.loading.set(true);
        self.error.set("");
        let role = if self.teacher { "teacher" } else { "student" };
        spawn_local(async move {
            let result = self
                .api
                .send(
                    Request::get(&format!("{API_BASE_URL}/api/{role}/dashboard")),
                    None,
                )
                .await;
            if self.request.try_get_untracked() != Some(request) {
                return;
            }
            match result {
                Ok(data) => self.data.set(data),
                Err(error) => {
                    self.data.set(Data::default());
                    self.error.set(error);
                }
            }
            self.loading.set(false);
        });
    }

    fn jump(self, target: Target) {
        // The course opener already guards changes of course. Also guard switching
        // between two submissions in a single mounted course.
        if self.nav.course.get_untracked() == Some(target.course) && !drafts::can_leave() {
            return;
        }
        self.open.run((target.course, target.section()));
        if self.nav.page.get_untracked() == Page::Course
            && self.nav.course.get_untracked() == Some(target.course)
        {
            self.link.set(Some(target));
        }
    }

    // Consume each link once, including links to a previously mounted tool.
    pub fn on_link(
        self,
        course: i64,
        assessment: bool,
        busy: RwSignal<bool>,
        load: impl Fn(Option<Target>) + 'static,
    ) {
        // A direct link can load the requested item without a preliminary list request.
        if !self
            .link
            .get_untracked()
            .is_some_and(|t| t.course == course && t.assessment == assessment)
        {
            load(None);
        }
        Effect::new(move |_| {
            if let Some(target) = self.link.get()
                && target.course == course
                && target.assessment == assessment
                && !busy.get()
            {
                self.link.set(None);
                load(Some(target));
            }
        });
    }
}

#[component]
pub(super) fn Actions(board: Board) -> impl IntoView {
    let teacher = board.teacher;
    let grading = move || board.nav.page.get() == Page::Grading;
    view! {
        <section class="card daily" hidden=move||!matches!(board.nav.page.get(),Page::Courses|Page::Grading)>
            <div class="side-heading">
                <h1 hidden=move||!grading()>"Grading queue"</h1>
                <h2 hidden=grading>{if teacher {"Teaching today"} else {"Your work"}}</h2>
                <button class="link-button" disabled=move||board.loading.get() on:click=move |_|board.refresh()>"Refresh"</button>
            </div>
            <Show when=move||board.loading.get()><p role="status">"Loading your work…"</p></Show>
            <Show when=move||!board.error.get().is_empty()><p role="alert">{move||board.error.get()}</p></Show>
            <Show when=move||!board.loading.get() && board.error.get().is_empty()>
                {if teacher {
                    view!{
                        <Show when=grading fallback=move||view!{<TeacherHome board=board />}>
                            <assignments::transcriber::Shortcut open=board.open />
                            <Queue board=board />
                        </Show>
                    }.into_any()
                }else{view!{<StudentHome board=board />}.into_any()}}
            </Show>
        </section>
    }
}

#[component]
fn StudentHome(board: Board) -> impl IntoView {
    let (tasks, feedback): (Vec<_>, Vec<_>) = board
        .data
        .get_untracked()
        .activities
        .into_iter()
        .partition(|a| a.feedback.is_none());
    let now = (Date::now() / 1000.) as i64;
    let overdue = tasks
        .iter()
        .filter(|a| !a.assessment && a.happened_at.is_some_and(|d| d < now))
        .count();
    let expanded = RwSignal::new(false);
    let remaining = tasks.len().saturating_sub(3);
    view! {
        {tasks.is_empty().then(||view!{<p>"You’re caught up. Open a course to revisit your lessons."</p>})}
        {(overdue>0).then(||view!{<p class="due-warning">{format!("{overdue} overdue")}</p>})}
        {tasks.into_iter().enumerate().map(|(index,item)|{
            let kind=if item.correction{"Correction"}else if item.assessment{"Assessment"}else{"Assignment"};
            let date=item.happened_at.map(|time|{
                let label=if item.assessment {"Time ends"}else if time<now{"Overdue"}else{"Due"};
                format!(" · {label} {}",assignments::local_time(time))
            }).unwrap_or_default();
            view!{<div hidden=move||{index>=3 && !expanded.get()}>
                <ActivityLink board=board item=item label=format!("{}{kind}{date}",if index==0{"Next activity · "}else{""}) />
            </div>}
        }).collect_view()}
        {(remaining>0).then(||view!{
            <button class="link-button" on:click=move |_|expanded.update(|v|*v = !*v)>{move||if expanded.get() {"Show less".into()}else{format!("Show {remaining} more")}}</button>
        })}
        <h3>"Recent feedback"</h3>
        {feedback.is_empty().then(||view!{<p>"Feedback will appear here when your teacher returns it."</p>})}
        {feedback.into_iter().map(|item|{
            let label=item.happened_at.map(assignments::local_time).unwrap_or_default();
            view!{<ActivityLink board=board item=item label=label />}
        }).collect_view()}
    }
}

#[component]
fn ActivityLink(board: Board, item: Activity, label: String) -> impl IntoView {
    let target = Target {
        course: item.course_id,
        item: item.item,
        assessment: item.assessment,
        submission: None,
        student_id: None,
    };
    view! {
        <button class="daily-row" on:click=move |_|board.jump(target)>
            <span><small>{label}</small><strong>{item.title}</strong><small>{item.course}</small>
                {item.feedback.map(|text|view!{<span class="excerpt">{text}</span>})}
            </span>
            <workspace::Icon name="Next" />
        </button>
    }
}

#[component]
fn TeacherHome(board: Board) -> impl IntoView {
    let (pending, follow): (Vec<_>, Vec<_>) = board
        .data
        .get_untracked()
        .work
        .into_iter()
        .partition(|w| w.submission.is_some());
    let count = pending.len();
    let more = follow.len().saturating_sub(3);
    let expanded = RwSignal::new(false);
    view! {
        <div class="grading-call">
            <strong>{match count{0=>"All caught up".into(),1=>"1 submission to review".into(),n=>format!("{n} submissions to review")}}</strong>
            <button class="primary-button" on:click=move |_|{board.filters.set(Filters::default());board.nav.go(Page::Grading);}>"Open grading queue"</button>
        </div>
        {pending.into_iter().next().map(|item|view!{<WorkLink board=board item=item reset=true />})}
        <h3>"Follow up"</h3>
        {follow.is_empty().then(||view!{<p>"No overdue work or outstanding corrections."</p>})}
        {follow.into_iter().enumerate().map(|(i,item)|view!{
            <div hidden=move||{i>=3 && !expanded.get()}><WorkLink board=board item=item reset=false /></div>
        }).collect_view()}
        {(more>0).then(||view!{<button class="link-button" on:click=move |_|expanded.update(|v|*v = !*v)>{move||if expanded.get(){"Show less".into()}else{format!("Show {more} more")}}</button>})}
    }
}

#[component]
fn WorkLink(board: Board, item: Work, reset: bool) -> impl IntoView {
    let target = item.target();
    let skills = item
        .skills
        .iter()
        .map(|s| skill_name(s))
        .collect::<Vec<_>>()
        .join(", ");
    let date = assignments::local_time(item.happened_at);
    view! {
        <button class="daily-row" on:click=move |_|{
            if reset {board.filters.set(Filters::default());}
            board.jump(target);
        }>
            <span>
                <small>{format!("{} · {date}",item.kind)}</small>
                <strong>{item.title}</strong><span>{item.student}</span>
                <small>{item.course}{if skills.is_empty(){String::new()}else{format!(" · {skills}")}}</small>
            </span>
            <workspace::Icon name="Next" />
        </button>
    }
}

fn skill_name(key: &str) -> &str {
    assessments::SKILLS
        .iter()
        .find(|(s, _)| *s == key)
        .map_or(key, |(_, label)| label)
}

#[component]
fn Queue(board: Board) -> impl IntoView {
    let filters = board.filters;
    let mut courses = BTreeMap::new();
    let mut students = BTreeMap::new();
    board.data.with_untracked(|d| {
        for row in d.work.iter().filter(|w| w.submission.is_some()) {
            courses.insert(row.course_id.to_string(), row.course.clone());
            students.insert(row.student_id.to_string(), row.student.clone());
        }
    });
    let total = board
        .data
        .with_untracked(|d| d.work.iter().filter(|w| w.submission.is_some()).count());
    // Preserve filters when the last matching submission has just been graded.
    let selected = filters.get_untracked();
    if !selected.course.is_empty() {
        courses
            .entry(selected.course)
            .or_insert("No pending work".into());
    }
    if !selected.student.is_empty() {
        students
            .entry(selected.student)
            .or_insert("No pending work".into());
    }
    view! {
        <div class="queue-filters">
            <label>"Class"<select on:change=move|e|filters.update(|f|f.course=event_target_value(&e))>
                <option value="" prop:selected=move||filters.with(|f|f.course.is_empty())>"All classes"</option>
                {courses.into_iter().map(|(id,name)|view!{<option value=id.clone() prop:selected=move||filters.with(|f|f.course==id)>{name}</option>}).collect_view()}
            </select></label>
            <label>"Student"<select on:change=move|e|filters.update(|f|f.student=event_target_value(&e))>
                <option value="" prop:selected=move||filters.with(|f|f.student.is_empty())>"All students"</option>
                {students.into_iter().map(|(id,name)|view!{<option value=id.clone() prop:selected=move||filters.with(|f|f.student==id)>{name}</option>}).collect_view()}
            </select></label>
            <label>"Skill"<select on:change=move|e|filters.update(|f|f.skill=event_target_value(&e))>
                <option value="" prop:selected=move||filters.with(|f|f.skill.is_empty())>"All skills"</option>
                {assessments::SKILLS.iter().map(|&(id,name)|view!{<option value=id prop:selected=move||filters.with(|f|f.skill==id)>{name}</option>}).collect_view()}
            </select></label>
            <label>"Submitted on"<input type="date" prop:value=move||filters.with(|f|f.date.clone()) on:input=move|e|filters.update(|f|f.date=event_target_value(&e)) /></label>
        </div>
        <div class="side-heading">
            <span role="status">{move||format!("{} of {total} pending · Oldest first",board.queue.with(Vec::len))}</span>
            <button class="link-button" on:click=move |_|filters.set(Filters::default())>"Clear filters"</button>
        </div>
        <Show when=move||board.queue.with(Vec::is_empty)>
            <p class="empty-state">{if total==0{"All caught up. New submissions will appear here."}else{"No submissions match these filters."}}</p>
        </Show>
        {move||board.queue.get().into_iter().map(|item|view!{<WorkLink board=board item=item reset=false />}).collect_view()}
    }
}

// Returning a grade removes the current row. Its successor then occupies
// the same slot. Wrap to the oldest remaining match at the end of the list.
fn next_target(rows: &[Work], target: Target, slot: usize) -> Option<Target> {
    if rows.is_empty() {
        return None;
    }
    let next = rows
        .iter()
        .position(|r| r.target() == target)
        .map_or(slot, |i| i + 1);
    let candidate = rows.get(next).unwrap_or(&rows[0]).target();
    (candidate != target).then_some(candidate)
}

#[component]
pub(super) fn ReviewNavigation(target: Target) -> impl IntoView {
    let board = expect_context::<Board>();
    let slot = board.queue.with_untracked(|rows| {
        rows.iter()
            .position(|r| r.target() == target)
            .unwrap_or_default()
    });
    let next = move || board.queue.with(|rows| next_target(rows, target, slot));
    view! {
        <div class="review-nav">
            <button type="button" class="link-button" on:click=move |_|board.nav.go(Page::Grading)>"Back to grading queue"</button>
            <span role="status">{move||if board.loading.get(){"Updating queue…".into()}else if !board.error.get().is_empty(){"Refresh the queue to continue.".into()}else{format!("{} pending",board.queue.with(Vec::len))}}</span>
            <button type="button" class="secondary-button" disabled=move||board.loading.get() || next().is_none()
                on:click=move |_|if let Some(t)=next(){board.jump(t)}>"Next submission"</button>
        </div>
    }
}

#[component]
pub(super) fn SavedComments(feedback: RwSignal<String>) -> impl IntoView {
    let board = expect_context::<Board>();
    let message = RwSignal::new("");
    let busy = RwSignal::new(false);
    let body = RwSignal::new(String::new());
    let change = move |id: Option<i64>| {
        let url = format!("{API_BASE_URL}/api/teacher/comments");
        let text = body.get_untracked();
        let (request, data) = match id {
            Some(id) => (Request::delete(&format!("{url}/{id}")), None),
            None => (Request::post(&url), Some(json!({"body":text.trim()}))),
        };
        busy.set(true);
        message.set("");
        spawn_local(async move {
            let result = board.api.send::<i64>(request, data).await;
            if board.data.is_disposed() {
                return;
            }
            match result {
                Ok(_) => {
                    board.refresh();
                    if id.is_none() {
                        body.try_set(String::new());
                    }
                    message.try_set(if id.is_none() {
                        "Comment saved."
                    } else {
                        "Comment removed."
                    });
                }
                Err(e) => {
                    message.try_set(e);
                }
            }
            busy.try_set(false);
        });
    };
    view! {
        <details class="saved-comments">
            <summary>"Saved comments"</summary>
            <small>"Only you can see this list. Insert a comment to add it to the feedback draft."</small>
            {move||board.data.with(|d|d.comments.iter().map(|c|{
                let id=c.id;
                let text=c.body.clone();
                view!{
                    <div class="comment-row">
                        <span>{c.body.clone()}</span>
                        <button type="button" class="link-button" on:click=move |_|{
                            let mut value=feedback.get_untracked();
                            if !value.is_empty(){value.push('\n');}
                            value.push_str(&text);
                            if value.encode_utf16().count()>4000 {message.set("This comment would exceed the feedback limit.");}
                            else{feedback.set(value);message.set("Added to feedback.");}
                        }>"Insert"</button>
                        <button type="button" class="link-button" disabled=move||busy.get() on:click=move |_|{
                            if window().confirm_with_message("Remove this saved comment?").unwrap_or(false){change(Some(id));}
                        }>"Remove"</button>
                    </div>
                }
            }).collect_view())}
            <label>"New reusable comment"<textarea rows="2" maxlength="500" disabled=move||busy.get() prop:value=move||body.get() on:input=move|e|body.set(event_target_value(&e)) /></label>
            <button type="button" class="secondary-button" disabled=move||busy.get() || body.with(|s|s.trim().is_empty()) on:click=move |_|change(None)>"Save comment"</button>
            <small role="status">{move||message.get()}</small>
            <Show when=move||!board.error.get().is_empty()>
                <button type="button" class="link-button" on:click=move |_|board.refresh()>"Retry loading comments"</button>
            </Show>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn submission(id: i64) -> Work {
        Work {
            course_id: 3,
            student_id: 8,
            course: "Mock".into(),
            student: "Student".into(),
            item: 1,
            submission: Some(id),
            title: "Practice".into(),
            kind: "Assessment".into(),
            skills: vec!["reading".into(), "writing".into()],
            happened_at: 123,
        }
    }

    #[test]
    fn next_keeps_position_after_grading_and_wraps() {
        let mut rows = vec![submission(1), submission(2), submission(3)];
        let middle = rows[1].target();
        let last = rows[2].target();
        assert_eq!(next_target(&rows, middle, 1).unwrap().submission, Some(3));
        assert_eq!(next_target(&rows, last, 2).unwrap().submission, Some(1));
        rows.remove(1);
        assert_eq!(next_target(&rows, middle, 1).unwrap().submission, Some(3));
        rows.remove(0);
        assert!(next_target(&rows, last, 0).is_none());
        assert!(next_target(&[], last, 0).is_none());
    }

    #[test]
    fn filters_combine_ids_and_all_skills_and_exclude_follow_up() {
        let mut row = submission(1);
        let mut filter = Filters {
            course: "3".into(),
            student: "8".into(),
            skill: "writing".into(),
            date: String::new(),
        };
        assert!(filter.matches(&row));
        filter.skill = "listening".into();
        assert!(!filter.matches(&row));
        filter.skill = "reading".into();
        row.course_id = 4;
        assert!(!filter.matches(&row));
        row.course_id = 3;
        row.student_id = 10;
        assert!(!filter.matches(&row));
        row.submission = None;
        assert!(!Filters::default().matches(&row));
    }
}

#[component]
pub(super) fn CommentPicker(comment: Signal<String>, insert: Callback<String>) -> impl IntoView {
    let board = expect_context::<Board>();
    view! {
        <Show when=move||board.data.with(|d|!d.comments.is_empty())>
            <label>"Insert saved comment"
                <select on:change=move|e|{
                    let select=event_target::<web_sys::HtmlSelectElement>(&e);
                    let value=select.value();
                    select.set_selected_index(0);
                    if !value.is_empty(){insert.run(value);}
                }>
                    <option value="">"Choose a comment"</option>
                    {move||board.data.with(|d|d.comments.iter().map(|c|{
                        let len=c.body.encode_utf16().count();
                        view!{<option value=c.body.clone() disabled=move||comment.with(|s|s.encode_utf16().count()+usize::from(!s.is_empty())+len>1000)>{c.body.clone()}</option>}
                    }).collect_view())}
                </select>
            </label>
        </Show>
    }
}
