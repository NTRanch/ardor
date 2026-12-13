//! Binary entry point: launch the surface builder's Rocket instance.

#![forbid(unsafe_code)]

#[rocket::launch]
fn rocket() -> rocket::Rocket<rocket::Build> {
    rocket_web_service_surface::build_rocket()
}
