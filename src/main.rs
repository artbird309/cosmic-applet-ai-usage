// SPDX-License-Identifier: MIT

mod app;
mod icons;
mod model;
mod settings;
mod usagebar;

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<app::AppModel>(())
}
