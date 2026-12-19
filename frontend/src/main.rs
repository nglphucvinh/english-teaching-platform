use leptos::prelude::*;

#[component]
fn App() -> impl IntoView {
    view! {
        <main>
            <h1>"English Teaching Platform"</h1>
            <p>"Full Rust MVP workspace initialized."</p>
        </main>
    }
}

fn main() {
    mount_to_body(App);
}
