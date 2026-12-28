//! ardor library surface: the maker server's modules, exposed
//! so the REQ-9 structural projection (see `projection`) and
//! the gate/store machinery can be consumed and tested as a
//! library. The `ardor` binary is a thin shell over this crate.

pub mod accounts;
pub mod animefx;
pub mod app;
pub mod avatar;
pub mod canon;
pub mod cel;
pub mod chains;
pub mod channels;
pub mod checks2d;
pub mod clipverify;
pub mod colour;
pub mod config;
pub mod contracts;
pub mod convgraph;
pub mod estaterig;
pub mod faces;
pub mod fill;
pub mod gate;
pub mod gates;
pub mod genesis;
pub mod guard;
pub mod loc;
pub mod localization_intake;
pub mod model;
pub mod osf;
pub mod parminject;
pub mod persona;
pub mod playtest;
pub mod pngcodec;
pub mod portraits;
pub mod production;
pub mod projection;
pub mod prove;
pub mod raster;
pub mod rig;
pub mod scene_record;
pub mod scenebuild;
pub mod server;
pub mod session;
pub mod sheet;
pub mod shotplan;
pub mod slidemode;
pub mod spritemotion;
pub mod spritesync;
pub mod store;
pub mod systems;
pub mod tables;
pub mod tasks;
pub mod text;
pub mod tools;
pub mod verdictpack;
pub mod vn;
