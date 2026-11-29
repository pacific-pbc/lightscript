//! tests/support/scratch_dirs.rs: a directory `fresh` makes is gone once
//! its process exits, whether its tests passed or failed, and the sweep
//! removes only the old directories named `<name>-<digits>` in its root,
//! never a file, a link, what a link leads to or another name, and never
//! sweeps a root that is a link. `sweep_once` sweeps each root once a
//! process, and `homed_scratch` (tests/support/lsc2_build.rs) sweeps every
//! checkout's home, skipping a home or a scratch folder that is a link, and
//! nothing when `lsc2-homes` is a link (`sweep_homes`). Each removal,
//! at exit, by the sweep or by a dropped `RemovedOnDrop` (also when its
//! test panics), takes a tree whose paths are longer than PATH_MAX too.
// lsc2_build.rs (`mod build` below) loads its own copy too; each copy is
// its own module, with its own `SWEPT`, so clippy's `duplicate_mod` is
// allowed here.
#[path = "support/scratch_dirs.rs"]
#[allow(clippy::duplicate_mod)]
mod scratch_dirs;

/// For `homed_scratch` and `sweep_homes`, which load their own copy of
/// scratch_dirs.rs.
#[path = "support/lsc2_build.rs"]
mod build;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

/// A new, empty folder for one test, outside the roots the two helpers
/// use, that no other invocation has (`exclusive`).
fn test_root(case: &str) -> PathBuf {
    scratch_dirs::exclusive(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("scratch-dirs-tests"), case)
}

/// More than 4,096 bytes, PATH_MAX on Linux; macOS's is 1,024.
const PAST_PATH_MAX: usize = 4_200;

/// Makes nested directories of 200-byte names under `dir`, each by its
/// name relative to the last (`cd -P`), as no call takes a path of PATH_MAX
/// bytes or more whole, and an empty file `leaf` in the deepest, whose path
/// is more than `PAST_PATH_MAX` bytes. Returns that path's length.
fn past_path_max(dir: &Path) -> usize {
    let name = "n".repeat(200);
    let mut length = dir.as_os_str().len();
    let mut script = String::new();
    while length + "/leaf".len() <= PAST_PATH_MAX {
        script.push_str(&format!("mkdir {name} && cd -P {name} && "));
        length += 1 + name.len();
    }
    script.push_str(": > leaf && test -f leaf");
    let status = Command::new("/bin/sh").arg("-c").arg(script).current_dir(dir).status().unwrap();
    assert!(status.success(), "the tree past PATH_MAX in {}", dir.display());
    length + "/leaf".len()
}

/// `path`'s own modification time set to a day and a minute ago.
fn make_old(path: &Path) {
    let then = SystemTime::now() - scratch_dirs::LEFT_FOR - Duration::from_secs(60);
    std::fs::File::open(path).unwrap().set_modified(then).unwrap();
}

/// Run by `exit_removes`, in a process of its own, where
/// `SCRATCH_DIRS_CHILD_ROOT` names its root: it makes three directories
/// there, one with a nested folder, one that it makes itself and gives to
/// `remove_at_exit`, and in each a
/// tree past PATH_MAX, writes their paths to `made`, and fails (a panic)
/// when `SCRATCH_DIRS_CHILD_FAIL` is set. In the suite's own run neither is
/// set, and it does nothing.
#[test]
fn child_for_the_exit_tests() {
    let Some(root) = std::env::var_os("SCRATCH_DIRS_CHILD_ROOT") else { return };
    let root = PathBuf::from(root);
    let one = scratch_dirs::fresh(&root, "one");
    std::fs::write(one.join("file"), "x").unwrap();
    let two = scratch_dirs::fresh(&root, "two");
    std::fs::create_dir_all(two.join("deep/er")).unwrap();
    let three = root.join(format!("three-{}", std::process::id()));
    std::fs::create_dir(&three).unwrap();
    scratch_dirs::remove_at_exit(&three);
    for made in [&one, &two, &three] {
        assert!(past_path_max(made) > PAST_PATH_MAX);
    }
    assert!(one.is_dir() && two.is_dir() && three.is_dir());
    std::fs::write(root.join("made"), format!("{}\n{}\n{}\n", one.display(), two.display(), three.display()))
        .unwrap();
    assert!(std::env::var_os("SCRATCH_DIRS_CHILD_FAIL").is_none(), "failing, as the parent test asked");
}

/// Runs `child_for_the_exit_tests` in a new process of this binary, to
/// fail or not, and checks that the directories it made are gone after
/// it exits.
fn exit_removes(case: &str, fail: bool) {
    let root = test_root(case);
    // Removes the child's trees past PATH_MAX also when a check below fails
    // or the child was killed before its own exit removed them.
    let gone = scratch_dirs::RemovedOnDrop(root.clone());
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "child_for_the_exit_tests", "--test-threads", "1"])
        .env("SCRATCH_DIRS_CHILD_ROOT", &root)
        .env_remove("SCRATCH_DIRS_CHILD_FAIL");
    if fail {
        command.env("SCRATCH_DIRS_CHILD_FAIL", "1");
    }
    let output = command.output().unwrap();
    assert_eq!(
        output.status.success(),
        !fail,
        "the child's exit: {}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout)
    );
    let made = std::fs::read_to_string(root.join("made")).unwrap();
    let made: Vec<&str> = made.lines().collect();
    assert_eq!(made.len(), 3, "{made:?}");
    for directory in made {
        assert!(Path::new(directory).starts_with(&root), "{directory}");
        assert!(!Path::new(directory).exists(), "{directory} is left after its process exited");
    }
    drop(gone);
    assert!(!root.exists(), "{} is left", root.display());
}

/// `remove_at_exit` refuses a path that is not a directory, such as a
/// file, rather than register what it could never remove.
#[test]
#[should_panic(expected = "is not a directory")]
fn remove_at_exit_refuses_what_is_not_a_directory() {
    let root = test_root("not-a-directory");
    let _gone = scratch_dirs::RemovedOnDrop(root.clone());
    let file = root.join("file");
    std::fs::write(&file, "x").unwrap();
    scratch_dirs::remove_at_exit(&file);
}

/// Run by `a_path_reused_after_an_early_removal_survives_the_exit`, in a
/// process of its own, where `SCRATCH_DIRS_REUSE_ROOT` names its root: it
/// registers two directories for removal at exit (one from `fresh`, one
/// it makes itself), removes both early, as a test may, and makes a new
/// directory with a file `replacement` at each path, as another process
/// with the same pid could; then writes the two paths to `made`. In the
/// suite's own run the variable is not set, and it does nothing.
#[test]
fn child_for_the_reuse_test() {
    let Some(root) = std::env::var_os("SCRATCH_DIRS_REUSE_ROOT") else { return };
    let root = PathBuf::from(root);
    let fresh = scratch_dirs::fresh(&root, "fresh");
    let own = root.join(format!("own-{}", std::process::id()));
    std::fs::create_dir(&own).unwrap();
    scratch_dirs::remove_at_exit(&own);
    for path in [&fresh, &own] {
        std::fs::remove_dir_all(path).unwrap();
        std::fs::create_dir(path).unwrap();
        std::fs::write(path.join("replacement"), "x").unwrap();
    }
    std::fs::write(root.join("made"), format!("{}\n{}\n", fresh.display(), own.display())).unwrap();
}

/// A directory registered for removal at exit, removed early and made
/// again at the same path by someone else, is not removed at exit: the
/// exit removal takes only the directory it registered.
#[test]
fn a_path_reused_after_an_early_removal_survives_the_exit() {
    let root = test_root("reuse");
    let gone = scratch_dirs::RemovedOnDrop(root.clone());
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_for_the_reuse_test", "--test-threads", "1"])
        .env("SCRATCH_DIRS_REUSE_ROOT", &root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "the child's exit: {}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout)
    );
    let made = std::fs::read_to_string(root.join("made")).unwrap();
    let made: Vec<&str> = made.lines().collect();
    assert_eq!(made.len(), 2, "{made:?}");
    for directory in made {
        assert!(Path::new(directory).starts_with(&root), "{directory}");
        assert!(
            Path::new(directory).join("replacement").exists(),
            "{directory}, made again after its early removal, was removed at exit"
        );
    }
    drop(gone);
    assert!(!root.exists(), "{} is left", root.display());
}

#[test]
fn a_passing_process_removes_its_directories_at_exit() {
    exit_removes("pass", false);
}

#[test]
fn a_failing_process_removes_its_directories_at_exit() {
    exit_removes("fail", true);
}

/// A `RemovedOnDrop` removes its directory, with a tree past PATH_MAX in
/// it, when the test that holds it panics part way: here a thread of this
/// test, so the test itself lives on to look.
#[test]
fn a_dropped_guard_removes_a_tree_past_path_max_after_a_panic() {
    let root = test_root("guard");
    // The test's own root, removed also when a check below fails.
    let gone = scratch_dirs::RemovedOnDrop(root.clone());
    let held = root.join("held");
    let thread_held = held.clone();
    let ran = std::thread::spawn(move || {
        let _gone = scratch_dirs::RemovedOnDrop(thread_held.clone());
        std::fs::create_dir(&thread_held).unwrap();
        let length = past_path_max(&thread_held);
        assert!(length > PAST_PATH_MAX);
        std::panic::panic_any(length);
    })
    .join();
    // The panic is the one after the tree was made, carrying its path's
    // length, not a failed setup step's.
    let payload = ran.expect_err("the thread did not panic");
    let length = payload.downcast_ref::<usize>().copied();
    assert!(
        length.is_some_and(|length| length > PAST_PATH_MAX),
        "the thread panicked before it made the tree: {:?}",
        payload.downcast_ref::<String>()
    );
    assert!(!held.exists(), "{} is left after its test panicked", held.display());
    // And it is no failure when the directory is already gone.
    drop(scratch_dirs::RemovedOnDrop(held.clone()));
    drop(gone);
    assert!(!root.exists(), "{} is left", root.display());
}

#[test]
fn the_sweep_removes_only_old_directories_named_for_a_pid() {
    let root = test_root("sweep");
    // Removes `old`'s tree past PATH_MAX also when a check below fails
    // before the sweep under test has removed it.
    let gone = scratch_dirs::RemovedOnDrop(root.clone());
    let directory = |name: &str| {
        let path = root.join(name);
        std::fs::create_dir_all(path.join("inside")).unwrap();
        path
    };
    let old = directory("old-123");
    // As a killed test leaves one: the sweep removes it all the same.
    assert!(past_path_max(&old.join("inside")) > PAST_PATH_MAX);
    let young = directory("young-456");
    let other_name = directory("run-cache");
    let no_pid = directory("name-");
    let not_digits = directory("name-12a");
    let file = root.join("file-789");
    std::fs::write(&file, "").unwrap();
    let target = test_root("sweep-target");
    let target_gone = scratch_dirs::RemovedOnDrop(target.clone());
    std::fs::write(target.join("kept"), "").unwrap();
    let link = root.join("link-321");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    for path in [&old, &other_name, &no_pid, &not_digits, &file] {
        make_old(path);
    }

    scratch_dirs::remove_left(&root, scratch_dirs::LEFT_FOR);
    assert!(!old.exists(), "an old directory named for a pid is left");
    for path in [&young, &other_name, &no_pid, &not_digits, &file] {
        assert!(path.exists(), "{} was removed", path.display());
    }

    // With no age to wait for, every entry is old, the link included.
    scratch_dirs::remove_left(&root, Duration::ZERO);
    assert!(!young.exists(), "a directory named for a pid is left at age zero");
    for path in [&other_name, &no_pid, &not_digits, &file] {
        assert!(path.exists(), "{} was removed", path.display());
    }
    assert!(link.symlink_metadata().is_ok(), "the link was removed");
    assert!(target.join("kept").exists(), "what the link leads to was removed");
    drop(gone);
    drop(target_gone);
    assert!(!root.exists() && !target.exists(), "{} or {} is left", root.display(), target.display());
}

/// An old and a young `<name>-<digits>` directory in `root`, the old one's
/// own modification time a day and a minute ago.
fn old_and_young(root: &Path) -> (PathBuf, PathBuf) {
    let old = root.join("old-123");
    let young = root.join("young-456");
    for path in [&old, &young] {
        std::fs::create_dir_all(path.join("inside")).unwrap();
    }
    make_old(&old);
    (old, young)
}

/// `fresh` makes its directory and sweeps nothing: a caller with a root of
/// its own sweeps first.
#[test]
fn fresh_makes_its_directory_and_sweeps_nothing() {
    let root = test_root("fresh");
    let (old, young) = old_and_young(&root);
    let made = scratch_dirs::fresh(&root, "made");
    let name = made.file_name().unwrap().to_str().unwrap().to_owned();
    let digits = name.strip_prefix(&format!("made-{}", std::process::id())).unwrap();
    assert!(!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()), "{name}");
    assert_eq!(made.parent(), Some(root.as_path()));
    assert!(made.is_dir());
    assert!(old.exists() && young.exists(), "fresh swept its root");
    std::fs::remove_dir_all(&root).unwrap();
}

/// Two invocations with the same pid and the same time, as in two pid
/// namespaces that share a target directory, get directories of their
/// own: `exclusive_with` skips a name that is there already (made with a
/// file in it, the exact first name it tries), leaves what is in it, and
/// gives each call a new empty one, still named for the sweep
/// (`<name>-<digits>`). `fresh_at` does the same for this process's pid.
#[test]
fn the_same_pid_never_gets_another_invocations_directory() {
    let root = test_root("same-pid");
    let gone = scratch_dirs::RemovedOnDrop(root.clone());
    let (pid, nanos) = (4_242, 1_700_000_000_000_000_000u128);
    // Another invocation's, at the first name tried, with a file in it.
    let theirs = root.join(format!("run-{pid}{nanos}000"));
    std::fs::create_dir(&theirs).unwrap();
    std::fs::write(theirs.join("theirs"), "x").unwrap();
    let one = scratch_dirs::exclusive_with(&root, "run", pid, nanos);
    let two = scratch_dirs::exclusive_with(&root, "run", pid, nanos);
    assert_eq!(one, root.join(format!("run-{pid}{nanos}001")));
    assert_eq!(two, root.join(format!("run-{pid}{nanos}002")));
    for made in [&one, &two] {
        assert!(made.is_dir(), "{}", made.display());
        assert_eq!(std::fs::read_dir(made).unwrap().count(), 0, "{} is not empty", made.display());
    }
    assert_eq!(std::fs::read_to_string(theirs.join("theirs")).unwrap(), "x", "theirs was emptied");

    let mine = root.join(format!("made-{}{nanos}000", std::process::id()));
    std::fs::create_dir(&mine).unwrap();
    std::fs::write(mine.join("kept"), "x").unwrap();
    let made = scratch_dirs::fresh_at(&root, "made", nanos);
    assert_eq!(made, root.join(format!("made-{}{nanos}001", std::process::id())));
    assert_eq!(std::fs::read_dir(&made).unwrap().count(), 0, "{} is not empty", made.display());
    assert_eq!(
        std::fs::read_to_string(mine.join("kept")).unwrap(),
        "x",
        "fresh emptied a directory it did not make"
    );
    drop(gone);
    assert!(!root.exists(), "{} is left", root.display());
}

/// In one process, `sweep_once` sweeps each of two roots by age: each
/// root's old directory goes and its young one stays. A root it has swept
/// is not swept again: an old directory made there after the first sweep
/// stays.
#[test]
fn sweep_once_sweeps_each_root_by_age() {
    let one = test_root("roots-one");
    let two = test_root("roots-two");
    let (old_one, young_one) = old_and_young(&one);
    let (old_two, young_two) = old_and_young(&two);
    scratch_dirs::sweep_once(&one);
    scratch_dirs::sweep_once(&two);
    assert!(!old_one.exists(), "the first root's old directory is left");
    assert!(!old_two.exists(), "the second root's old directory is left");
    assert!(young_one.exists(), "the first root's young directory was removed");
    assert!(young_two.exists(), "the second root's young directory was removed");
    let (again, _) = old_and_young(&one);
    scratch_dirs::sweep_once(&one);
    assert!(again.exists(), "sweep_once swept a root it had already swept");
    std::fs::remove_dir_all(&one).unwrap();
    std::fs::remove_dir_all(&two).unwrap();
}

/// A root that is a link is never swept, even at age zero: what it leads
/// to keeps its old `<name>-<digits>` directory.
#[test]
fn a_root_that_is_a_link_is_never_swept() {
    let outside = test_root("linked-root-outside");
    let (old, young) = old_and_young(&outside);
    let parent = test_root("linked-root");
    let link = parent.join("root");
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    scratch_dirs::remove_left(&link, Duration::ZERO);
    scratch_dirs::sweep_once(&link);
    assert!(old.exists() && young.exists(), "a sweep followed a root that is a link");
    std::fs::remove_dir_all(&parent).unwrap();
    std::fs::remove_dir_all(&outside).unwrap();
}

/// `homed_scratch` sweeps the scratch folder of another checkout's home
/// under `lsc2-homes` by age, as it does its own, and follows no link: not
/// a home that is a link, nor a home's `scratch` that is one.
#[test]
fn homed_scratch_sweeps_every_homes_scratch_by_age_and_follows_no_link() {
    /// Removes this test's homes from `lsc2-homes` when dropped, also when
    /// a check fails, as no sweep removes a home itself.
    struct Homes(Vec<PathBuf>);
    impl Drop for Homes {
        fn drop(&mut self) {
            for home in &self.0 {
                if scratch_dirs::real_dir(home) {
                    let _ = std::fs::remove_dir_all(home);
                } else {
                    let _ = std::fs::remove_file(home);
                }
            }
        }
    }
    let homes = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("lsc2-homes");
    // A home no other invocation has (`exclusive`); the other two are
    // named for its digits, so they are this invocation's too, and each
    // fails rather than take one that is there. Each goes in `made` once
    // made, so a failed step removes what this test made and nothing else.
    let other = scratch_dirs::exclusive(&homes, "scratch-dirs-test");
    let mut made = Homes(vec![other.clone()]);
    let id = other.file_name().unwrap().to_str().unwrap().rsplit_once('-').unwrap().1.to_owned();
    let linked_home = homes.join(format!("scratch-dirs-test-link-{id}"));
    let home_with_link = homes.join(format!("scratch-dirs-test-scratchlink-{id}"));

    std::fs::create_dir(other.join("scratch")).unwrap();
    let (old, young) = old_and_young(&other.join("scratch"));

    // A home that is a link to a folder with a scratch folder of its own.
    let linked_home_target = test_root("linked-home");
    std::fs::create_dir_all(linked_home_target.join("scratch")).unwrap();
    let (linked_home_old, _) = old_and_young(&linked_home_target.join("scratch"));
    std::os::unix::fs::symlink(&linked_home_target, &linked_home).unwrap();
    made.0.push(linked_home.clone());

    // A real home whose `scratch` is a link.
    let linked_scratch_target = test_root("linked-scratch");
    let (linked_scratch_old, _) = old_and_young(&linked_scratch_target);
    std::fs::create_dir(&home_with_link).unwrap();
    made.0.push(home_with_link.clone());
    std::os::unix::fs::symlink(&linked_scratch_target, home_with_link.join("scratch")).unwrap();

    let scratch = build::homed_scratch("scratch-dirs-test");
    assert!(scratch.is_dir());
    assert!(!old.exists(), "another home's old directory is left");
    assert!(young.exists(), "another home's young directory was removed");
    assert!(linked_home_old.exists(), "the sweep followed a home that is a link");
    assert!(linked_scratch_old.exists(), "the sweep followed a scratch folder that is a link");

    std::fs::remove_dir_all(&linked_home_target).unwrap();
    std::fs::remove_dir_all(&linked_scratch_target).unwrap();
}

/// `sweep_homes`, which `homed_scratch` calls on `lsc2-homes`, sweeps
/// nothing when that folder is a link, and sweeps the same homes when given
/// the real folder: a home's old directory stays behind the link and goes
/// by the real path.
#[test]
fn sweep_homes_never_sweeps_a_homes_folder_that_is_a_link() {
    let real = test_root("linked-homes-real");
    std::fs::create_dir_all(real.join("home/scratch")).unwrap();
    let (old, young) = old_and_young(&real.join("home/scratch"));
    let parent = test_root("linked-homes");
    let link = parent.join("lsc2-homes");
    std::os::unix::fs::symlink(&real, &link).unwrap();

    build::sweep_homes(&link);
    assert!(old.exists(), "the sweep followed a homes folder that is a link");
    build::sweep_homes(&real);
    assert!(!old.exists(), "the real homes folder's old directory is left");
    assert!(young.exists(), "the real homes folder's young directory was removed");

    std::fs::remove_dir_all(&parent).unwrap();
    std::fs::remove_dir_all(&real).unwrap();
}
