# openstage-open-course

Joins the package checks ([`crates/inspect`](../inspect)) to the player ([`crates/track-server`](../track-server)).
The app window uses it, and the command-line runner can. It has no Tauri dependency.

- `Track::choose` remembers a package file and `Track::open` opens it: checks it, unpacks it to a temporary folder and
  starts its server. Opening replaces the package that was open before.
- A package with problems still opens. If it can't be unpacked safely, `Opened::cannot_play` says why.
- Items are played by their position in `report.items`, because a faulty package can use an identifier twice.
- `Track::report` and `Track::save_report` give the test report ([`crates/report`](../report)) on the open package.
- The temporary folder is deleted when another package is opened or the `Track` is dropped. A program that ends without
  dropping it leaves the folder behind.

`examples/bridge.rs` answers the same commands as the window's program, over standard input and output. The browser
tests in `tests/ui/course.spec.ts` use it to run the real page against the real checks and player.
