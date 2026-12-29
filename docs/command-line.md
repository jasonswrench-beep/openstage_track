# Testing from the command line

`openstage-track-cli` tests a package and writes a report without opening a window. A build can run it, and so can
another program, for a **Test in Track** button. The package is a zip, or a `cmi5.xml` by itself. It plays the course in the same browser as Track's window, with the
same code, so both give the same report for the same package, scenario and profile. Only the times differ.

On a Mac the program is inside the app: `OpenStage Track.app/Contents/MacOS/openstage-track-cli`. Call it there by its
whole path. Don't copy it out, because it uses the app's settings.

```
openstage-track-cli course.zip --report report.html
openstage-track-cli course.zip --report report.html --report report.json --scenario quiz.json --profile strict
```

| Option | Meaning |
| --- | --- |
| `--report <file>` | Required. Where to write the report. The end of the name picks the type: `.html`, `.pdf` or `.json`. Give it more than once for more types. A file that is there is replaced. |
| `--scenario <which>` | A built-in scenario's id, or a [scenario file](scenarios.md) ending in `.json`. Can be given more than once. Without it, Track runs every built-in scenario that needs no person and fits the course's standard. |
| `--profile <which>` | A built-in LMS profile's id, or a [profile file](profiles.md) ending in `.json`. Can be given more than once, and then the report compares them side by side. Without it: `standard`, which is the only one for cmi5 and xAPI courses. |
| `--lesson <which>` | A lesson's identifier, or its number in the package, from 1. Can be given more than once. Without it, Track runs every lesson that talks to an LMS. |
| `--checks-only` | Checks the package and doesn't play it. |
| `--list` | Lists the built-in scenarios and profiles. |
| `--help`, `--version` | |

## Scenarios that need a person

Most built-in scenarios ask a person to play part of the course, because only the author knows how to pass it. The
runner refuses those. Run the scenario once in Track's window, choose **Save scenario with my clicks** in the results, and
give that file to the runner. Track repeats the clicks each time.

## How it ends

| Code | Meaning |
| --- | --- |
| 0 | Nothing failed. There can be warnings. |
| 1 | Something failed: a package check, a scenario, or the package can't be played. The report says what. |
| 2 | The test could not be made, for example because the command has a mistake. The reason is on standard error. |

A line for each result goes to standard output as it comes, for people to read. Programs should read the JSON report
instead. Its `outcome` is `pass`, `warning`, `fail` or `notRun`, and its fields are explained in
[`crates/report`](../crates/report/README.md#the-json).

## Calling it from another program

1. Find it. The installer puts `openstage-track-cli.exe` beside `openstage-track.exe`, and writes that folder to the
   default value of the registry key `HKEY_CURRENT_USER\Software\Jason Wrench\OpenStage Track`. Then check that
   `openstage-track-cli.exe` is in that folder. If the key or the file isn't there, Track isn't installed. Uninstalling
   version 0.1.0 leaves the key behind. On a Mac, ask Launch Services for the app `org.openstage.track`, and add
   `Contents/MacOS/openstage-track-cli` to its path.
2. Export the package to a temporary file.
3. Start the runner with the package and `--report`, once with `.json` to read and once with `.html` to show. Pass each
   argument by itself, not one line of text, so that spaces in file names do no harm. Hide its console window, for
   example with the `CREATE_NO_WINDOW` flag.
4. Wait for it to end, which can take a minute or more, and look at the code.

To let the author play the course as well, start `openstage-track.exe` with the package as its only argument.

The runner can work while Track's window is open. It uses the WebView2 runtime, which Track's installer adds if it is
missing. If you have to stop it early, its unpacked copy of the course stays in the temporary folder, in a folder whose
name starts with `openstage-track-`.

## What differs without a window

- **Message boxes** are answered at once, as if the learner chose OK. In the window a person has to do that.
- **Windows that the course opens** are kept out of sight.
- **Sound** is off, and **downloads** are refused.
- **Lessons on other websites** (cmi5 and xAPI) need an internet connection, and the runner opens them like any other.
- **Files added in Track's window** are not known to the runner. Name each one in the command.
