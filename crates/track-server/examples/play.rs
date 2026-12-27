//! Plays an unpacked package without the Track window.
//!
//! `cargo run --example play -- <folder> <launch file> [sco settings as JSON]`
//!
//! Open the printed address in a browser, then type a command and press Enter.
//! Every answer is one line of JSON.

use std::error::Error;
use std::io::{self, BufRead};

use track_server::{Sco, Settings, TrackServer};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(folder), Some(launch)) = (args.next(), args.next()) else {
        return Err("usage: play <folder> <launch file> [sco settings as JSON]".into());
    };
    let mut sco: Sco = match args.next() {
        Some(json) => serde_json::from_str(&json)?,
        None => Sco::new("sco", ""),
    };
    sco.launch = launch;

    let server = TrackServer::start(folder, Settings::default())?;
    println!("{}", server.launch(sco.clone())?);
    eprintln!("Commands: log, data, relaunch, new, end, quit");
    for line in io::stdin().lock().lines() {
        match line?.trim() {
            "log" => println!("{}", serde_json::to_string(&server.log())?),
            "data" => println!("{}", serde_json::to_string(&server.data())?),
            "relaunch" => println!("{}", server.launch(sco.clone())?),
            "new" => println!("{}", server.launch_new_attempt(sco.clone())?),
            "end" => server.end_launch(),
            "quit" => break,
            other => eprintln!("Unknown command: {other}"),
        }
    }
    Ok(())
}
