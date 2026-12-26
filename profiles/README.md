# LMS profile library

Each file here makes Track act like one kind of learning management system (LMS). The next release of Track lists it in
the scenario bar beside the built-in ones. You don't need to program to add one.

## Use one now

Download the file, then choose **Add file** in Track's scenario bar.

## Add one

1. Find out how the system behaves. Play a course in it that sends more text than allowed, or that closes without
   finishing, and see what is left. The system's own documentation counts too.
2. Write the file. Copy one from this folder and change it. [LMS profile files](../docs/profiles.md) explains every
   field. Write down only what you know; the rest follows the standard.
3. Try it. Choose **Add file** in Track, run a scenario with it, and see that the result matches the real system.
4. Open a pull request that adds the file to this folder. On GitHub, **Add file** above the file list does it without
   any other program. In the description, say:
   - what you did in the system and what it did, or the address of the page that documents it
   - the standard and, if you know it, the version of the system
   - which scenario you ran in Track with the profile

An automatic check then reads the file and says in the pull request what to correct. A person reads it after that.

## What a file needs

- The file's name is its `id` and `.json`, such as `keeps-more-text.json`. An `id` has small letters, digits and hyphens.
- The `name` is short and says what the system does, such as "Keeps more text".
- The `description` says in one or two sentences what is different and what that means for a course.
- Names of elements and statuses are spelled as in the standard.
- No other profile, here or built in, behaves the same.
- Describe the behavior and don't name the product. Systems change with versions and settings, and a file here would
  soon be wrong about one. The pull request is the place to say which system you tested.
- Leave out names of people and organizations, and anything private.

By adding a file you agree to share it under this project's [license](../LICENSE).

## Check it yourself

With [Rust](https://rustup.rs) installed, run this in `crates/scenario`:

```
cargo run --example check-profiles
```
