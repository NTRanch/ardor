//! Binary entry point: renders the app once to stdout through the
//! SSR route. A browser entry point (feature `csr`,
//! `yew::Renderer::<App>::new().render()`) is added by the project
//! that instantiates this template.
#![forbid(unsafe_code)]

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let html = yew_web_app_surface::render_app().await;
    println!("{html}");
}
