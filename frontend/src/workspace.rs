use super::*;
use accounts::Api;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Page {
    Courses,
    Grading,
    Tools,
    Calendar,
    Inbox,
    Resources,
    Profile,
    Course,
    Create,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ReviewTarget {
    Pronunciation(i64),
    Preview(i64),
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct CheckLink {
    pub course: Option<i64>,
    pub review: i64,
    pub target: ReviewTarget,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum SpeakingView {
    History,
    Review(i64),
}

#[derive(Clone, Copy)]
pub(super) struct Navigation {
    pub page: RwSignal<Page>,
    pub course: RwSignal<Option<i64>>,
    pub section: RwSignal<&'static str>,
    pub unread: RwSignal<i64>,
    pub check_target: RwSignal<Option<CheckLink>>,
    pub check_refresh: RwSignal<u32>,
    tools_view: RwSignal<Option<SpeakingView>>,
    course_view: RwSignal<Option<SpeakingView>>,
    pub calendar_stale: RwSignal<bool>,
    pub calendar_day: RwSignal<Option<i64>>,
    // Tools and Speaking can both stay mounted when switching workspace pages.
    tools_check: RwSignal<bool>,
    course_check: RwSignal<bool>,
    leave_dialog: NodeRef<leptos::html::Dialog>,
    pending_leave: RwSignal<Option<LeaveRequest>>,
}

struct LeaveRequest {
    check: RwSignal<bool>,
    proceed: Box<dyn FnOnce() + Send + Sync>,
}

impl Navigation {
    pub fn new() -> Self {
        Self {
            page: RwSignal::new(Page::Courses),
            course: RwSignal::new(None),
            section: RwSignal::new("Lessons"),
            unread: RwSignal::new(0),
            check_target: RwSignal::new(None),
            check_refresh: RwSignal::new(0),
            tools_view: RwSignal::new(None),
            course_view: RwSignal::new(None),
            calendar_stale: RwSignal::new(false),
            calendar_day: RwSignal::new(None),
            tools_check: RwSignal::new(false),
            course_check: RwSignal::new(false),
            leave_dialog: NodeRef::new(),
            pending_leave: RwSignal::new(None),
        }
    }

    pub fn speaking_view(self, course: Option<i64>) -> RwSignal<Option<SpeakingView>> {
        if course.is_some() {
            self.course_view
        } else {
            self.tools_view
        }
    }

    pub fn speaking_visible(self, course: Option<i64>) -> bool {
        match course {
            Some(_) => {
                self.page.get() == Page::Course
                    && self.course.get() == course
                    && self.section.get() == "Speaking"
            }
            None => self.page.get() == Page::Tools,
        }
    }

    pub fn open_check(self, target: CheckLink) {
        self.leave_review(move || {
            if !drafts::can_leave() {
                return;
            }
            self.check_target.set(Some(target));
            if let Some(course) = target.course {
                self.course.set(Some(course));
                self.section.set("Speaking");
                self.navigate(Page::Course);
            } else {
                self.navigate(Page::Tools);
            }
        });
    }

    pub fn refresh_checks(self) {
        self.check_refresh.try_update(|n| *n = n.wrapping_add(1));
    }

    pub fn pronunciation_check(self, course: Option<i64>) -> RwSignal<bool> {
        if course.is_some() {
            self.course_check
        } else {
            self.tools_check
        }
    }

    pub fn leave_review(self, proceed: impl FnOnce() + Send + Sync + 'static) {
        match self.page.get_untracked() {
            Page::Tools => self.confirm_check(self.tools_check, proceed),
            Page::Course if self.section.get_untracked() == "Speaking" => {
                self.confirm_check(self.course_check, proceed)
            }
            _ => proceed(),
        }
    }

    fn confirm_check(self, check: RwSignal<bool>, proceed: impl FnOnce() + Send + Sync + 'static) {
        if !check.get_untracked() {
            proceed();
        } else if let Some(dialog) = self.leave_dialog.get_untracked()
            && dialog.show_modal().is_ok()
        {
            self.pending_leave.set(Some(LeaveRequest {
                check,
                proceed: Box::new(proceed),
            }));
        }
    }

    fn close_prompt(self, leave: bool) {
        let request = self.pending_leave.try_update(Option::take).flatten();
        if let Some(dialog) = self.leave_dialog.get_untracked() {
            dialog.close();
        }
        if leave
            && let Some(request) = request
            && request.check.get_untracked()
        {
            (request.proceed)();
        }
    }

    pub fn go(self, page: Page) {
        if page != self.page.get_untracked() {
            self.leave_review(move || self.navigate(page));
        } else {
            self.navigate(page);
        }
    }

    fn navigate(self, page: Page) {
        self.page.set(page);
        window().scroll_to_with_x_and_y(0., 0.);
        request_animation_frame(move || {
            if let Some(main) = document().get_element_by_id("workspace")
                && let Some(el) =
                    leptos::wasm_bindgen::JsCast::dyn_ref::<web_sys::HtmlElement>(&main)
            {
                let _ = el.focus();
            }
        });
    }

    pub fn open(self, id: i64, section: &'static str) {
        // Leaving Speaking already prompted before the course library or
        // grading queue opened. Don't interrupt a confirmed switch twice.
        self.leave_review(move || {
            self.course.set(Some(id));
            self.section.set(section);
            self.navigate(Page::Course);
        });
    }
}

#[component]
fn LeaveCheck(nav: Navigation) -> impl IntoView {
    // The server can confirm the check while the teacher is deciding.
    Effect::new(move |_| {
        if nav
            .pending_leave
            .with(|pending| pending.as_ref().is_some_and(|r| !r.check.get()))
        {
            nav.close_prompt(false);
        }
    });
    view! {
        <dialog class="voice-confirm check-leave" node_ref=nav.leave_dialog
            aria-labelledby="leave-check-title" aria-describedby="leave-check-help"
            on:cancel=move |_: web_sys::Event|nav.close_prompt(false)>
            <h2 id="leave-check-title">"Leave this review?"</h2>
            <p id="leave-check-help">"The server hasn’t confirmed your pronunciation check yet. Wait for confirmation so you can return to the result later."</p>
            <div class="course-actions">
                <button type="button" class="primary-button" autofocus
                    on:click=move |_|nav.close_prompt(false)>"Stay on this page"</button>
                <button type="button" class="link-button"
                    on:click=move |_|nav.close_prompt(true)>"Leave anyway"</button>
            </div>
        </dialog>
    }
}

#[component]
pub(super) fn Icon(name: &'static str) -> impl IntoView {
    let path = match name {
        "Courses" | "Lessons" => "M12 6Q7 3 2 5V19Q7 17 12 20Q17 17 22 19V5Q17 3 12 6V20",
        "Calendar" => {
            "M5 5H19Q21 5 21 7V19Q21 21 19 21H5Q3 21 3 19V7Q3 5 5 5ZM3 10H21M8 3V7M16 3V7M8 15H11"
        }
        "Inbox" => "M3 5H21V19H3ZM3 6L12 13L21 6",
        "Resources" => "M3 3H8V21H3ZM8 6H13V21H8ZM14 5L18 4L22 20L18 21ZM4 16H7",
        "Tools" => "M21 4L17 8L14 5L18 1A6 6 0 0 0 10 9L2 17A3 3 0 0 0 6 21L14 13A6 6 0 0 0 21 4Z",
        "Writing" => "M4 16L16 4L20 8L8 20L3 21ZM13 7L17 11M13 21H21",
        "Interview" => "M3 4H17V14H9L5 18V14H3ZM19 9H21V19H18V22L14 19H10",
        "Discussion" => "M2 5H22V17H14L9 22V17H2ZM7 11H7.2M12 11H12.2M17 11H17.2",
        "Lock" => "M5 10H19V21H5ZM8 10V7A4 4 0 0 1 16 7V10M12 15V17",
        "Suggest" => "M10 4Q11 12 18 13Q11 14 10 22Q9 14 2 13Q9 12 10 4ZM19 2V8M16 5H22",
        "Search" => "M17 10A7 7 0 1 1 3 10A7 7 0 1 1 17 10ZM15 15L21 21",
        "Add" => "M12 4V20M4 12H20",
        "Next" => "M4 12H20M14 6L20 12L14 18",
        "Back" => "M20 12H4M10 6L4 12L10 18",
        "Sign out" => "M10 4H4V20H10M10 12H21M16 7L21 12L16 17",
        "Progress" => "M4 20V14M12 20V9M20 20V4",
        "Students" => {
            "M12 8A4 4 0 1 1 4 8A4 4 0 1 1 12 8ZM2 20Q2 15 8 15T14 20M16 4Q22 8 16 12M17 15Q22 16 22 20"
        }
        "Assignments" | "Grading" => "M9 5H5V21H19V5H15M9 3H15V7H9ZM9 13L11 15L15 11",
        "Speaking" => {
            "M9 5A3 3 0 0 1 15 5V11A3 3 0 0 1 9 11ZM5 10V11A7 7 0 0 0 19 11V10M12 18V22M8 22H16"
        }
        "Practice" => "M5 3V21M6 4H20L16 9L20 14H6",
        "Assessments" => "M5 3H19V21H5ZM9 8H15M9 12H15M9 16H12",
        _ => "",
    };
    view! { <svg class="icon" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d=path /></svg> }
}

#[component]
pub(super) fn Brand() -> impl IntoView {
    view! {
        <span class="brand">
            <svg width="38" height="36" viewBox="0 0 38 36" aria-hidden="true">
                <circle cx="19" cy="8" r="6" fill="#eba338"/>
                <path fill="currentColor" d="M2 7Q12 8 17.5 16V32Q11 26 2 26ZM36 7Q26 8 20.5 16V32Q27 26 36 26Z"/>
            </svg>
            "IELTS Classroom"
        </span>
    }
}

// Mount a tool on first visit, then keep it alive so switching views preserves unsaved work.
#[component]
pub(super) fn Tool(visible: Signal<bool>, children: ChildrenFn) -> impl IntoView {
    let visited = RwSignal::new(false);
    Effect::new(move |_| {
        if visible.get() {
            visited.set(true);
        }
    });
    view! {
        <div hidden=move || !visible.get()>
            <Show when=move || visited.get()>{children()}</Show>
        </div>
    }
}

#[component]
pub(super) fn Workspace(
    nav: Navigation,
    session: Session,
    api: Api,
    on_logout: Callback<()>,
    open: Callback<(i64, &'static str)>,
    #[prop(optional)] on_course: Option<Callback<(courses::TeacherCourse, &'static str)>>,
    children: Children,
) -> impl IntoView {
    let teacher = on_course.is_some();
    let name = session.user.display_name.clone();
    let initials = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    let pages = [
        (Page::Courses, "Courses"),
        (Page::Grading, "Grading"),
        (Page::Tools, "Tools"),
        (Page::Calendar, "Calendar"),
        (Page::Inbox, "Inbox"),
        (Page::Resources, "Resources"),
    ];
    let home = move || nav.page.get() == Page::Courses;
    let profile = StoredValue::new(session);
    provide_context(nav);
    let board = dashboard::Board::new(api, teacher, nav, open);
    provide_context(board);
    view! {
        <div class="classroom" class:teacher-courses=teacher>
            {teacher.then(||view!{<LeaveCheck nav=nav />})}
            <a class="skip-link" href="#workspace">"Skip to workspace"</a>
            <header class="masthead">
                <div class="mast-inner">
                    <Brand />
                    <nav aria-label="Workspace">
                        {pages.into_iter().filter(move |(page,_)|teacher || !matches!(page,Page::Resources|Page::Grading|Page::Tools)).map(|(page,label)|{
                            let active = move || nav.page.get()==page || (page==Page::Courses && matches!(nav.page.get(),Page::Course|Page::Create));
                            view! {
                                <button aria-current=move || active().then_some("page") on:click=move |_|nav.go(page)>
                                    <Icon name=label />{label}
                                    {(page==Page::Inbox).then(||view!{
                                        <Show when=move ||nav.unread.get().is_positive()>
                                            <span class="badge">{move || nav.unread.get()}</span>
                                        </Show>
                                    })}
                                </button>
                            }
                        }).collect_view()}
                    </nav>
                    <div class="account-tools">
                        <button title="My profile" aria-label=format!("My profile · {initials}") class="avatar" aria-current=move ||(nav.page.get()==Page::Profile).then_some("page")
                            on:click=move |_|nav.go(Page::Profile)>{initials.clone()}</button>
                        <button title="Sign out" aria-label="Sign out" on:click=move |_|{
                            let check=if nav.tools_check.get_untracked(){nav.tools_check}else{nav.course_check};
                            nav.confirm_check(check, move ||if drafts::can_leave(){clear_token();on_logout.run(());});
                        }><Icon name="Sign out" /></button>
                    </div>
                </div>
            </header>
            <main id="workspace" tabindex="-1" class="page-shell">
                <header class="welcome" hidden=move ||!home()>
                    <div>
                        <p class="eyebrow">{if teacher {"Teacher workspace"} else {"Student workspace"}}</p>
                        <h1>{format!("Welcome, {name}")}</h1>
                    </div>
                    {teacher.then(||view!{<button class="primary-button new-course" on:click=move |_|nav.go(Page::Create)><Icon name="Add" />"New course"</button>})}
                </header>
                <div class="dashboard" class:home=home>
                    <div class="work-area">
                        <dashboard::Actions board=board />
                        <div hidden=move || !matches!(nav.page.get(), Page::Courses|Page::Course|Page::Create)>
                            <button class="link-button back" hidden=home on:click=move |_|nav.go(Page::Courses)><Icon name="Back" />"All courses"</button>
                            {children()}
                        </div>
                        <Tool visible=Signal::derive(move ||nav.page.get()==Page::Profile)>
                            <profile::ProfilePanel session=profile.get_value() on_logout=on_logout />
                        </Tool>
                        {teacher.then(||view!{
                            <Tool visible=Signal::derive(move ||nav.page.get()==Page::Tools)>
                                <assignments::transcriber::Reviews api=api course=None teacher=true active=true />
                            </Tool>
                        })}
                        {on_course.map(|changed|view!{
                            <Tool visible=Signal::derive(move ||nav.page.get()==Page::Resources)>
                                <library::Hub api=api>
                                    <curricula::Panel api=api on_course=changed />
                                </library::Hub>
                            </Tool>
                        })}
                        <Tool visible=Signal::derive(move ||nav.page.get()==Page::Calendar)>
                            <section class="card calendar"><h2>"Weekly calendar"</h2><calendar::Week api=api manager=teacher target=nav.calendar_day /></section>
                        </Tool>
                    </div>
                    <Show when=home><calendar::Upcoming api=api nav=nav manager=teacher /></Show>
                    <communication::InboxPanel api=api nav=nav teacher=teacher />
                </div>
            </main>
        </div>
    }
}

fn matches_course(course: &Course, query: &str, status: &str) -> bool {
    (status.is_empty() || course.status == status)
        && (query.is_empty() || course.title.to_lowercase().contains(query))
}

#[component]
pub(super) fn Library(
    courses: Signal<Vec<Course>>,
    teacher: bool,
    open: Callback<(i64, &'static str)>,
) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let status = RwSignal::new(String::new());
    let filtered = Memo::new(move |_| {
        let term = query.get().trim().to_lowercase();
        let state = status.get();
        courses.with(|items| {
            items
                .iter()
                .filter(|item| matches_course(item, &term, &state))
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    view! {
        <section class="library">
            <div class="library-heading">
                <h2>{if teacher {"Course library"} else {"My courses"}}<span class="count-label" aria-live="polite">{move||filtered.with(Vec::len)}</span></h2>
                <div class="filters" hidden=move ||courses.with(|c|c.len()<2) && query.get().is_empty() && status.get().is_empty()>
                    <label class="search"><Icon name="Search" />
                        <input type="search" aria-label="Search courses" placeholder="Search courses" prop:value=move||query.get()
                            on:input=move|e|query.set(event_target_value(&e)) />
                    </label>
                    <select aria-label="Course status" prop:value=move||status.get() on:change=move|e|status.set(event_target_value(&e))>
                        <option value="">"All statuses"</option>
                        <option value="active">"Active"</option>
                        {teacher.then(|| view!{<option value="draft">"Draft"</option>})}
                        <option value="completed">"Completed"</option>
                        {teacher.then(|| view!{<option value="archived">"Archived"</option>})}
                    </select>
                </div>
            </div>
            <Show when=move ||courses.with(Vec::is_empty)>
                <p class="empty-state">{if teacher {"Choose New course to create your first draft, or start with a template in Resources."}else{"When your teacher enrolls you in an active course, it will appear here."}}</p>
            </Show>
            <Show when=move ||!courses.with(Vec::is_empty) && filtered.with(Vec::is_empty)>
                <p class="empty-state" role="status">"No courses match your filters. "
                    <button class="link-button" on:click=move |_|{query.set(String::new()); status.set(String::new());}>"Clear filters"</button>
                </p>
            </Show>
            <div class="library-list">
                {move ||filtered.get().into_iter().map(|course|{
                    let id=course.id;
                    let archived=course.status=="archived";
                    let draft=course.status=="draft";
                    let title=course.title.clone();
                    let quick_links=match (teacher,draft) {
                        (true,true)=>vec!["Lessons","Students"],
                        (true,false)=>vec!["Students","Assignments","Progress"],
                        (false,_)=>vec!["Lessons","Assignments","Progress"],
                    };
                    view!{
                        <article class="card course-tile" data-course-id=id>
                            <button class="tile-main" on:click=move |_|open.run((id,"Lessons"))>
                                <CourseSummary course=course teacher=teacher />
                                <Icon name="Next" />
                            </button>
                            {(!archived).then(||view!{
                                <div class="quick-links">
                                    {quick_links.into_iter().map(|tab|view!{
                                        <button aria-label=format!("{tab} for {title}") on:click=move |_|open.run((id,tab))><Icon name=tab />{tab}</button>
                                    }).collect_view()}
                                </div>
                            })}
                        </article>
                    }
                }).collect_view()}
            </div>
        </section>
    }
}

#[component]
pub(super) fn CourseSummary(course: Course, teacher: bool) -> impl IntoView {
    let months = course
        .duration_months
        .map(|m| format!("{m} month{}", if m == 1 { "" } else { "s" }));
    let count = course.lesson_count;
    view! {
        <span class="cover" data-cover=course.id.rem_euclid(4) aria-hidden="true"><Icon name="Courses"/></span>
        <span class="tile-text">
            <span class="course-status" data-status=course.status.clone()>{course.status.clone()}</span>
            <strong>{course.title}</strong>
            <span class="course-meta">
                {course.target_band.map(|band|view!{<span>{format!("Target band {band}")}</span>})}
                {months.map(|duration|view!{<span>{duration}</span>})}
                {(!teacher).then(||view!{<span>{format!("{count} lesson{}",if count==1{""}else{"s"})}</span>})}
            </span>
        </span>
    }
}

#[component]
pub(super) fn CourseSections(
    api: Api,
    nav: Navigation,
    course: Course,
    teacher: bool,
    children: Children,
) -> impl IntoView {
    let id = course.id;
    let active = course.status == "active";
    let draft = course.status == "draft";
    let mut tabs = vec!["Lessons"];
    if teacher {
        tabs.push("Students");
    }
    if !draft {
        tabs.extend([
            "Assignments",
            "Practice",
            "Speaking",
            "Assessments",
            "Progress",
        ]);
    }
    let selected = nav.section;
    view! {
        <nav class="course-tabs" aria-label="Course sections">
            {tabs.into_iter().map(|tab|view!{
                <button aria-pressed=move ||(selected.get()==tab).to_string() on:click=move |_|{
                    if selected.get_untracked()!=tab {nav.leave_review(move ||selected.set(tab));}
                }>
                    <Icon name=tab />{tab}
                </button>
            }).collect_view()}
        </nav>
        <div hidden=move ||selected.get()!="Lessons">{children()}</div>
        {teacher.then(||view!{
            <Tool visible=Signal::derive(move ||selected.get()=="Students")><enrollments::Roster api=api course=id /></Tool>
        })}
        {(!draft).then(||view!{
            <Tool visible=Signal::derive(move ||selected.get()=="Assignments")><assignments::Assignments api=api course=id teacher=teacher active=active /></Tool>
            <Tool visible=Signal::derive(move ||selected.get()=="Speaking")><assignments::transcriber::Reviews api=api course=Some(id) teacher=teacher active=active /></Tool>
            <Tool visible=Signal::derive(move ||selected.get()=="Practice")><assessments::practice::Practice api=api course=id teacher=teacher active=active /></Tool>
            <Tool visible=Signal::derive(move ||selected.get()=="Assessments")><assessments::Assessments api=api course=id teacher=teacher active=active /></Tool>
            <Tool visible=Signal::derive(move ||selected.get()=="Progress")><progress::Progress api=api course=id teacher=teacher active=active /></Tool>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn course_search_combines_title_and_status() {
        let course = Course {
            title: "IELTS Writing".into(),
            status: "draft".into(),
            ..Course::default()
        };
        assert!(matches_course(&course, "", ""));
        assert!(matches_course(&course, "writing", "draft"));
        assert!(!matches_course(&course, "writing", "active"));
        assert!(!matches_course(&course, "speaking", "draft"));
    }
}
