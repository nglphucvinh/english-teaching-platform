use super::*;
use accounts::Api;
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Clone, Deserialize)]
struct Student {
    name: String,
    current_band: Option<String>,
    target_band: Option<String>,
    course_target: Option<String>,
    attendance: Vec<Visit>,
    lessons: Vec<Lesson>,
    homework: Vec<Homework>,
    assessments: Vec<Assessment>,
}
#[derive(Clone, Deserialize)]
struct Visit {
    event: i64,
    title: String,
    starts_at: i64,
    status: String,
}
#[derive(Clone, Deserialize)]
struct Lesson {
    id: i64,
    title: String,
    completed: bool,
    version: i64,
    vocabulary: Option<String>,
}
#[derive(Clone, Deserialize)]
struct Homework {
    title: String,
    submitted: bool,
    overdue: bool,
    revision: bool,
    score: Option<i64>,
    feedback: Option<String>,
}
#[derive(Clone, Deserialize)]
struct Assessment {
    id: i64,
    title: String,
    submitted: bool,
    score: Option<i64>,
    maximum: i64,
    feedback: Option<String>,
    band: Option<String>,
    questions: Vec<Question>,
}
#[derive(Clone, Deserialize)]
struct Question {
    skill: String,
    points: i64,
    mark: i64,
    objective: bool,
}

#[derive(Clone, Copy, Default)]
struct Ratio {
    earned: i64,
    possible: i64,
}
impl Ratio {
    fn add(&mut self, earned: i64, possible: i64) {
        self.earned += earned;
        self.possible += possible;
    }
    fn attendance(&mut self, status: &str) {
        match status {
            "present" | "late" => self.add(1, 1),
            "absent" => self.add(0, 1),
            _ => (),
        }
    }
    fn percent(self) -> String {
        if self.possible == 0 {
            "—".into()
        } else {
            format!("{:.0}%", 100.0 * self.earned as f64 / self.possible as f64)
        }
    }
    fn fraction(self) -> String {
        format!("{} / {}", self.earned, self.possible)
    }
}

#[derive(Default)]
struct Summary {
    attendance: Ratio,
    homework: Ratio,
    lessons: Ratio,
    assessments: Ratio,
    skills: BTreeMap<String, Ratio>,
    overdue: usize,
    absences: usize,
}

fn summarize(students: &[Student]) -> Summary {
    let mut summary = Summary::default();
    for student in students {
        for visit in &student.attendance {
            summary.attendance.attendance(&visit.status);
            summary.absences += usize::from(visit.status == "absent");
        }
        for lesson in &student.lessons {
            summary.lessons.add(i64::from(lesson.completed), 1);
        }
        for task in &student.homework {
            summary
                .homework
                .add(i64::from(task.submitted && !task.revision), 1);
            summary.overdue += usize::from(task.overdue);
        }
        for paper in &student.assessments {
            if let Some(score) = paper.score {
                summary.assessments.add(score, paper.maximum);
                for q in &paper.questions {
                    summary
                        .skills
                        .entry(q.skill.clone())
                        .or_default()
                        .add(q.mark, q.points);
                }
            }
        }
    }
    summary
}

#[derive(Clone, Copy)]
struct Panel {
    api: Api,
    course: i64,
    teacher: bool,
    active: bool,
    data: RwSignal<Option<Vec<Student>>>,
    error: RwSignal<&'static str>,
    busy: RwSignal<bool>,
}
impl Panel {
    fn url(self) -> String {
        format!("{API_BASE_URL}/api/courses/{}/progress", self.course)
    }
    fn load(self) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set("");
        self.data.set(None);
        spawn_local(async move {
            let response = self.api.send(Request::get(&self.url()), None).await;
            if self.busy.is_disposed() {
                return;
            }
            match response {
                Ok(students) => self.data.set(Some(students)),
                Err(e) => self.error.set(e),
            }
            self.busy.set(false);
        });
    }
}

#[component]
pub(super) fn Progress(api: Api, course: i64, teacher: bool, active: bool) -> impl IntoView {
    let panel = Panel {
        api: api.with_conflict(
            "Your progress changed or this course closed. Refresh progress before editing.",
        ),
        course,
        teacher,
        active,
        data: RwSignal::new(None),
        error: RwSignal::new(""),
        busy: RwSignal::new(false),
    };
    panel.load();
    view! {
        <section class="progress-panel">
            <div class="section-heading">
                <h3>{if teacher{"Class progress"}else{"My progress"}}</h3>
                <button class="link-button" disabled=move||panel.busy.get() on:click=move|_|panel.load()>"Refresh progress"</button>
            </div>
            <Show when=move||panel.busy.get()><p role="status">"Updating progress…"</p></Show>
            <Show when=move||!panel.error.get().is_empty()><p class="error-message" role="alert">{move||panel.error.get()}</p></Show>
            {move||panel.data.get().map(|mut students|{
                if students.is_empty(){
                    view!{<p class="empty-state">"No active students in this course."</p>}.into_any()
                }else if teacher{
                    view!{<ClassReport panel=panel students=students />}.into_any()
                }else{
                    view!{<Individual panel=panel student=students.remove(0) />}.into_any()
                }
            })}
        </section>
    }
}

#[component]
fn Metrics(summary: Summary, done: RwSignal<i64>) -> impl IntoView {
    let mut skills = summary.skills.into_iter().collect::<Vec<_>>();
    skills.sort_by(|(_, left), (_, right)| {
        (left.earned * right.possible).cmp(&(right.earned * left.possible))
    });
    view! {
        <div class="report-metrics">
            <div><span>"Lessons complete"</span><strong>{move||format!("{} / {}",done.get(),summary.lessons.possible)}</strong></div>
            <div><span>"Homework submitted"</span><strong>{summary.homework.fraction()}</strong></div>
            <div><span>"Attendance"</span><strong>{summary.attendance.percent()}</strong><small>{summary.attendance.fraction()}</small></div>
            <div><span>"Assessment average"</span><strong>{summary.assessments.percent()}</strong><small>{format!("{} points",summary.assessments.fraction())}</small></div>
        </div>
        <small>"Attendance includes late arrivals and excludes excused absences and cancellations. Assessment averages use points from graded work."</small>
        {(!skills.is_empty()).then(||view!{
            <h4>"Skills to review"</h4>
            {skills.into_iter().map(|(skill,ratio)|{
                let label=assessments::SKILLS.iter().find(|(key,_)|*key==skill).map_or(skill.as_str(),|(_,name)|*name).to_owned();
                view!{
                    <div class="skill-row">
                        <span>{label.clone()}</span>
                        <progress aria-label=label max=ratio.possible value=ratio.earned></progress>
                        <b>{ratio.percent()}</b>
                    </div>
                }
            }).collect_view()}
        })}
    }
}

fn attendance_trend(students: &[Student]) -> Vec<(i64, String, Ratio)> {
    let mut sessions = BTreeMap::new();
    for visit in students.iter().flat_map(|s| &s.attendance) {
        let item = sessions
            .entry((visit.starts_at, visit.event))
            .or_insert_with(|| (visit.title.clone(), Ratio::default()));
        item.1.attendance(&visit.status);
    }
    sessions
        .into_iter()
        .rev()
        .filter(|(_, (_, rate))| rate.possible > 0)
        .take(6)
        .map(|((date, _), (title, rate))| (date, title, rate))
        .collect()
}

fn common_misses(students: &[Student]) -> Vec<String> {
    let mut misses = BTreeMap::new();
    for paper in students.iter().flat_map(|s| &s.assessments) {
        for (index, q) in paper.questions.iter().enumerate() {
            if q.objective && q.mark == 0 {
                *misses
                    .entry((paper.id, &paper.title, index + 1))
                    .or_insert(0) += 1;
            }
        }
    }
    let mut repeated = misses
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .collect::<Vec<_>>();
    repeated.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    repeated
        .into_iter()
        .take(5)
        .map(|((_, title, n), count)| format!("{title} · Question {n} missed by {count} students"))
        .collect()
}

#[component]
fn ClassReport(panel: Panel, students: Vec<Student>) -> impl IntoView {
    let summary = summarize(&students);
    let done = RwSignal::new(summary.lessons.earned);
    let trend = attendance_trend(&students);
    let misses = common_misses(&students);
    let selected = RwSignal::new(None::<usize>);
    view! {
        <Metrics summary=summary done=done />
        {(!trend.is_empty()).then(||view!{
            <h4>"Recent attendance"</h4>
            {trend.into_iter().map(|(date,title,rate)|view!{
                <div class="report-row">
                    <span>{title}<small>{assignments::local_time(date)}</small></span>
                    <b>{format!("{} · {}",rate.fraction(),rate.percent())}</b>
                </div>
            }).collect_view()}
        })}
        {(!misses.is_empty()).then(||view!{
            <h4>"Common mistakes"</h4>
            {misses.into_iter().map(|m|view!{<p>{m}</p>}).collect_view()}
        })}
        <h4>{format!("Individual reports · {}",students.len())}</h4>
        <small>"Open a student to review results. Follow-up flags show absences and overdue homework."</small>
        {students.into_iter().enumerate().map(|(index,student)|{
            let stats=summarize(std::slice::from_ref(&student));
            let open=move||selected.get()==Some(index);
            let follow=stats.overdue>0 || stats.absences>0;
            view!{
                <button class="report-student" aria-expanded=move||open().to_string()
                    on:click=move|_|selected.update(|current|*current=if *current==Some(index){None}else{Some(index)})>
                    <strong>{student.name.clone()}</strong>
                    <span>{format!("Attendance {} · Assessments {}",stats.attendance.percent(),stats.assessments.percent())}</span>
                    {follow.then(||view!{<b>{format!("Follow up · {} absent · {} overdue",stats.absences,stats.overdue)}</b>})}
                </button>
                <Show when=open><Individual panel=panel student=student.clone() /></Show>
            }
        }).collect_view()}
        <p>"To record attendance, complete or cancel the event in Weekly calendar and choose Attendance."</p>
    }
}

#[component]
fn Individual(panel: Panel, student: Student) -> impl IntoView {
    let stats = summarize(std::slice::from_ref(&student));
    let done = RwSignal::new(stats.lessons.earned);
    let band = student
        .assessments
        .iter()
        .find_map(|paper| paper.band.clone());
    let editable = !panel.teacher && panel.active;
    view! {
        <div class="individual-progress">
            <div class="report-bands">
                {(!panel.teacher).then(||view!{
                    <span>{format!("Current IELTS · {}",student.current_band.as_deref().unwrap_or("Not set"))}</span>
                    <span>{format!("Personal target · {}",student.target_band.as_deref().unwrap_or("Not set"))}</span>
                })}
                {student.course_target.map(|target|view!{<span>{format!("Course target · {target}")}</span>})}
                {band.map(|value|view!{<span>{format!("Latest indicative band · {value}")}</span>})}
            </div>
            <Metrics summary=stats done=done />
            <details>
                <summary>{if panel.teacher{"Lesson progress"}else{"Lesson progress and vocabulary"}}</summary>
                {student.lessons.is_empty().then(||view!{<p>"No published lessons yet."</p>})}
                {student.lessons.into_iter().map(|lesson|{
                    if editable{
                        view!{<LessonLog panel=panel lesson=lesson done=done />}.into_any()
                    }else{
                        view!{
                            <div class="report-row"><span>{lesson.title}</span><b>{if lesson.completed{"Complete"}else{"Incomplete"}}</b></div>
                            {lesson.vocabulary.map(|text|view!{<p class="report-note">{text}</p>})}
                        }.into_any()
                    }
                }).collect_view()}
            </details>
            <details>
                <summary>"Attendance history"</summary>
                {student.attendance.is_empty().then(||view!{<p>"No attendance recorded yet."</p>})}
                {student.attendance.into_iter().map(|a|view!{
                    <div class="report-row">
                        <span>{a.title}<small>{assignments::local_time(a.starts_at)}</small></span>
                        <b>{attendance::label(&a.status).to_owned()}</b>
                    </div>
                }).collect_view()}
            </details>
            <details>
                <summary>"Homework and feedback"</summary>
                {student.homework.is_empty().then(||view!{<p>"No homework assigned."</p>})}
                {student.homework.into_iter().map(|h|{
                    let status=if h.revision{"Correction requested"}else if h.feedback.is_some(){"Reviewed"}else if h.submitted{"Submitted"}else{"To do"};
                    let score=h.score.map(|s|format!(" · {s}/100")).unwrap_or_default();
                    let due=if h.overdue{" · Overdue"}else{""};
                    view!{
                        <div class="report-row"><span>{h.title}</span><b>{format!("{status}{due}{score}")}</b></div>
                        {h.feedback.map(|f|view!{<p class="report-note">{f}</p>})}
                    }
                }).collect_view()}
            </details>
            <details>
                <summary>"Assessment results and feedback"</summary>
                {student.assessments.is_empty().then(||view!{<p>"No published assessments."</p>})}
                {student.assessments.into_iter().map(|paper|{
                    let status=match paper.score{
                        Some(points)=>format!("{points} / {}",paper.maximum),
                        None if paper.submitted=>"Awaiting review".into(),
                        None=>"Not submitted".into(),
                    };
                    view!{
                        <div class="report-row"><span>{paper.title}</span><b>{status}</b></div>
                        {paper.band.map(|b|view!{<small>{format!("Indicative band {b}")}</small>})}
                        {paper.feedback.map(|f|view!{<p class="report-note">{f}</p>})}
                    }
                }).collect_view()}
            </details>
        </div>
    }
}

#[component]
fn LessonLog(panel: Panel, lesson: Lesson, done: RwSignal<i64>) -> impl IntoView {
    let version = RwSignal::new(lesson.version);
    let completed = RwSignal::new(lesson.completed);
    let saved = RwSignal::new(lesson.completed);
    let words = RwSignal::new(lesson.vocabulary.unwrap_or_default());
    let error = RwSignal::new("");
    let notice = RwSignal::new(false);
    let submit = move |e: SubmitEvent| {
        e.prevent_default();
        if panel.busy.get_untracked() {
            return;
        }
        error.set("");
        notice.set(false);
        panel.busy.set(true);
        let checked = completed.get_untracked();
        let data = json!({"version":version.get_untracked(),"completed":checked,"vocabulary":words.get_untracked()});
        spawn_local(async move {
            let url = format!("{}/lessons/{}", panel.url(), lesson.id);
            let response = panel
                .api
                .send::<i64>(Request::patch(&url), Some(data))
                .await;
            if panel.busy.is_disposed() {
                return;
            }
            panel.busy.set(false);
            if version.is_disposed() {
                return;
            }
            match response {
                Ok(next) => {
                    if saved.get_untracked() != checked {
                        done.update(|n| *n += if checked { 1 } else { -1 });
                        saved.set(checked);
                    }
                    version.set(next);
                    notice.set(true);
                }
                Err(message) => error.set(message),
            }
        });
    };
    let busy = move || panel.busy.get();
    view! {
        <form class="account-form lesson-progress" on:submit=submit on:input=move|_|notice.set(false)>
            <strong>{lesson.title}</strong>
            <label class="toggle"><input type="checkbox" prop:checked=lesson.completed disabled=busy
                on:change=move|e|completed.set(event_target_checked(&e)) />"Lesson complete"</label>
            <label>"Vocabulary learned (private)"<textarea maxlength="2000" rows="2" prop:value=words.get_untracked()
                disabled=busy on:input=move|e|words.set(event_target_value(&e)) /></label>
            <button class="secondary-button" disabled=busy>"Save lesson progress"</button>
            <Show when=move||notice.get()><small role="status">"Lesson progress saved."</small></Show>
            <Show when=move||!error.get().is_empty()><p role="alert" class="error-message">{move||error.get()}</p></Show>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn learner() -> Student {
        serde_json::from_value(json!({
            "name":"Student",
            "lessons":[{"id":1,"title":"Essay","completed":true,"version":1}],
            "attendance":[],
            "homework":[
                {"title":"Part 1","overdue":true,"revision":true,"submitted":true},
                {"title":"Part 2","overdue":false,"revision":false,"submitted":true}
            ],
            "assessments":[
                {"id":1,"title":"Reading","score":0,"maximum":1,"submitted":true,"questions":[
                    {"skill":"reading","points":1,"mark":0,"objective":true}
                ]},
                {"id":2,"title":"Mock","score":3,"maximum":3,"submitted":true,"questions":[
                    {"skill":"reading","points":3,"mark":3,"objective":true}
                ]},
                {"id":3,"title":"Final","score":null,"maximum":20,"submitted":false,"questions":[]}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn reports_weight_graded_points_and_exclude_pending_work() {
        let students = [learner(), learner()];
        let summary = summarize(&students);
        assert_eq!(summary.assessments.percent(), "75%");
        assert_eq!(summary.skills["reading"].fraction(), "6 / 8");
        assert_eq!(summary.homework.fraction(), "2 / 4");
        assert_eq!(summary.overdue, 2);
        assert_eq!(summary.lessons.fraction(), "2 / 2");
        assert_eq!(summary.attendance.percent(), "—");
        assert_eq!(
            common_misses(&students),
            ["Reading · Question 1 missed by 2 students"]
        );
        assert!(common_misses(&students[..1]).is_empty());
    }

    #[test]
    fn attendance_counts_late_and_groups_occurrences_separately() {
        let mut first = learner();
        for (index, status) in [
            "late",
            "present",
            "excused",
            "cancelled_by_teacher",
            "cancelled_by_student",
        ]
        .iter()
        .enumerate()
        {
            first.attendance.push(Visit {
                event: index as i64,
                starts_at: index as i64,
                title: "Lesson".into(),
                status: status.to_string(),
            });
        }
        let mut second = learner();
        second.attendance.push(Visit {
            event: 0,
            starts_at: 0,
            title: "Lesson".into(),
            status: "absent".into(),
        });
        let students = [first, second];
        let stats = summarize(&students);
        assert_eq!(stats.absences, 1);
        assert_eq!(stats.attendance.fraction(), "2 / 3");
        let trend = attendance_trend(&students);
        assert_eq!(trend.len(), 2);
        assert_eq!(trend[0].2.percent(), "100%");
        assert_eq!(trend[1].2.percent(), "50%");
    }
}
