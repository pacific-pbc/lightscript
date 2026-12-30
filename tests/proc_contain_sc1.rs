//! Live Darwin SC1 hardening, separate from the PR1 API fixtures.
//!
//! All native code below is generated into the test's fresh scratch directory.
//! No helper signals PID 1 or a process it did not create. Escapees have an
//! alarm even if an assertion fails. The port-inventory helper runs INSIDE the
//! tested process (DYLD_INSERT_LIBRARIES), not in a child with a different
//! Mach namespace. Missing injection is a failure, never a successful skip.
//!
//! The ten-ancestor fixture deliberately clears inherited dormant exception
//! slots in each native intermediary, then execs the next LightScript hop.
//! These are ten real ancestor starts and ten real random runtime tokens,
//! NOT ten simultaneous supported tracking levels. It tests token retention
//! and ordering, not containment after deliberate loss of Layer 1 rights.

#![cfg_attr(not(target_os = "macos"), allow(dead_code, unused_imports))]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}

fn fresh(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
        .join("proc_contain_sc1")
        .join(format!("{name}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn built(dir: &Path, name: &str, source: &str, target: Option<&str>) -> PathBuf {
    let src = dir.join(format!("{name}.lsc"));
    let exe = dir.join(name);
    std::fs::write(&src, source).unwrap();
    let mut cmd = Command::new(lsc_test_compiler::path());
    cmd.args(["build", "--dev"]);
    if let Some(target) = target {
        cmd.args(["--target", target]);
    }
    let out = cmd.arg(&src).arg("-o").arg(&exe).output().unwrap();
    assert!(out.status.success(), "build {name}: {}{}", text(&out.stdout), text(&out.stderr));
    exe
}

fn native(dir: &Path, name: &str, source: &str, dylib: bool) -> PathBuf {
    let src = dir.join(format!("{name}.c"));
    let exe = dir.join(if dylib { format!("{name}.dylib") } else { name.to_string() });
    std::fs::write(&src, source).unwrap();
    let mut cmd = Command::new("/usr/bin/clang");
    cmd.args(["-O2", "-Wall", "-Wextra", "-Werror"]);
    if dylib {
        cmd.arg("-dynamiclib");
    }
    let out = cmd.arg(&src).arg("-o").arg(&exe).output().unwrap();
    assert!(out.status.success(), "native {name}: {}", text(&out.stderr));
    exe
}

/// Bounded run, also usable interactively for the inventory handshake. A
/// timeout only signals this run's still-unreaped, owned process group.
struct Run {
    child: Child,
    lines: Receiver<String>,
    stderr: Receiver<Vec<u8>>,
    seen: Vec<String>,
    began: Instant,
    done: bool,
}

impl Run {
    fn start(mut cmd: Command) -> Self {
        cmd.process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let (send, errors) = channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stderr.read_to_end(&mut bytes);
            let _ = send.send(bytes);
        });
        Self { child, lines, stderr: errors, seen: Vec::new(), began: Instant::now(), done: false }
    }

    fn line(&mut self) -> String {
        let line = self
            .lines
            .recv_timeout(Duration::from_secs(45).saturating_sub(self.began.elapsed()))
            .unwrap_or_else(|e| {
                let status = self.child.try_wait();
                let errors = self.stderr.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
                panic!(
                    "run did not produce a line: {e}; status {status:?}; seen {:?}; stderr: {}",
                    self.seen,
                    text(&errors)
                );
            });
        self.seen.push(line.clone());
        line
    }

    fn finish(self) -> Output {
        self.finish_after(|| {})
    }

    fn finish_after(mut self, after_exit: impl FnOnce()) -> Output {
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(self.began.elapsed() < Duration::from_secs(45), "run exceeded 45 seconds");
            std::thread::sleep(Duration::from_millis(5));
        };
        self.done = true;
        // Observe the owned incarnation before pipe draining or marker
        // windows can hide a cleanup that completed only after exit.
        after_exit();
        // A failed containment can leave a finite escapee holding the pipes.
        // Its native alarm is 15 s, independent of the runtime under test.
        while let Ok(line) = self.lines.recv_timeout(Duration::from_secs(16)) {
            self.seen.push(line);
        }
        let stderr = self.stderr.recv_timeout(Duration::from_secs(16)).expect("stderr never closed");
        let stdout = if self.seen.is_empty() { String::new() } else { self.seen.join("\n") + "\n" };
        Output { status, stdout: stdout.into_bytes(), stderr }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if !self.done && matches!(self.child.try_wait(), Ok(None)) {
            // Child is still ours and unreaped; its group ID cannot be reused.
            unsafe {
                kill(-(self.child.id() as i32), 9);
            }
            let _ = self.child.wait();
        }
    }
}

fn command(exe: &Path, args: &[&Path]) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    cmd
}

fn succeeds(out: &Output, expected: &str) {
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), expected, "stderr: {}", text(&out.stderr));
}

const COMMON: &str = r#"
fn appears[fs, clock](path: str) waits -> bool:
  let i = 0
  while i < 1000:
    found <= fs.exists(path)
    if (found catch false): return true
    await clock.sleepMs(5)
    now i = i.add(1, saturate)
  false
"#;

const NATIVE_HELPER: &str = r#"
#include <sys/types.h>
#include <sys/event.h>
#include <sys/sysctl.h>
#include <sys/time.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <mach/mach.h>
#include <libproc.h>
#include <unistd.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <signal.h>
#include <errno.h>
static void mark(const char *dir, const char *name, const char *value) {
    char path[4096];
    if (snprintf(path, sizeof(path), "%s/%s", dir, name) >= (int)sizeof(path)) _exit(80);
    int fd = open(path, O_WRONLY|O_CREAT|O_TRUNC, 0600);
    if (fd < 0 || write(fd, value, strlen(value)) != (ssize_t)strlen(value) || close(fd)) _exit(81);
}
static int exists(const char *dir, const char *name) {
    char path[4096];
    if (snprintf(path, sizeof(path), "%s/%s", dir, name) >= (int)sizeof(path)) _exit(82);
    return access(path, F_OK) == 0;
}
static struct kinfo_proc info(pid_t pid) {
    int mib[] = {CTL_KERN, KERN_PROC, KERN_PROC_PID, pid};
    struct kinfo_proc kp; size_t n = sizeof(kp); memset(&kp, 0, n);
    if (sysctl(mib, 4, &kp, &n, NULL, 0) || n != sizeof(kp)) _exit(83);
    return kp;
}
int main(int argc, char **argv) {
    alarm(15);
    if (argc < 2) return 84;
    if (!strcmp(argv[1], "state")) {
        if (argc != 3) return 85;
        struct kinfo_proc kp = info((pid_t)atoi(argv[2]));
        printf("%d\n", kp.kp_proc.p_stat); return 0;
    }
    if (!strcmp(argv[1], "pid1")) {
        struct kinfo_proc kp = info(1);
        if (kp.kp_eproc.e_ucred.cr_uid == geteuid()) return 86;
        unsigned char identity[56]; memset(identity, 0, sizeof(identity));
        if (proc_pidinfo(1, 17, 1, identity, sizeof(identity)) != (int)sizeof(identity)) return 87;
        /* Register read-only NOTE_EXIT with EV_RECEIPT; never send a signal,
           not even signal 0, to this foreign process. */
        int q = kqueue(); if (q < 0) return 88;
        struct kevent change, receipt;
        EV_SET(&change, 1, EVFILT_PROC, EV_ADD|EV_ENABLE|EV_RECEIPT, NOTE_EXIT, 0, NULL);
        struct timespec zero = {0, 0};
        int n = kevent(q, &change, 1, &receipt, 1, &zero);
        if (n != 1 || !(receipt.flags & EV_ERROR) || receipt.data != 0) return 89;
        if (close(q)) return 90;
        puts("cross-uid pid1 identity/state/NOTE_EXIT registered; no signals"); return 0;
    }
    if (!strcmp(argv[1], "gone")) {
        if (argc != 3) return 110;
        char path[4096]; snprintf(path,sizeof(path),"%s/ready",argv[2]);
        FILE *f=fopen(path,"r"); if(!f) return 111;
        int pid=0; unsigned long long original=0;
        int fields=fscanf(f,"%d %llu",&pid,&original); fclose(f);
        if(fields!=2 || pid<2 || !original) return 112;
        uint64_t identity[7]={0};
        errno=0; int n=proc_pidinfo(pid,17,1,identity,sizeof(identity));
        if(n==0 && (errno==ESRCH || errno==0)) return 0;
        if(n!=(int)sizeof(identity)) return 113;
        if(identity[2]!=original) return 0;
        struct kinfo_proc kp=info(pid);
        return kp.kp_proc.p_stat==5 ? 0 : 114;
    }
    if (!strcmp(argv[1], "slots")) {
        if(argc!=6) return 115;
        unsigned flags=(unsigned)strtoul(argv[2],NULL,0);
        mach_port_t self=mach_task_self(),port=MACH_PORT_NULL;
        if(task_set_exception_ports(self,0x210,MACH_PORT_NULL,EXCEPTION_DEFAULT,5)) return 116;
        if(flags&0x210) {
            if(mach_port_allocate(self,MACH_PORT_RIGHT_RECEIVE,&port)) return 117;
            if(mach_port_insert_right(self,port,port,MACH_MSG_TYPE_MAKE_SEND)) return 118;
            if(task_set_exception_ports(self,flags&0x210,port,EXCEPTION_DEFAULT,5)) return 119;
            if(flags&0x400) {
                if(mach_port_mod_refs(self,port,MACH_PORT_RIGHT_RECEIVE,-1)) return 120;
            }
        }
        /* Keep the receive owner alive in a distinct task across exec.
           A receive right owned only by the execing task can die there. */
        pid_t child=fork(); if(child<0) return 123;
        if(child==0) {
            alarm(15);
            const char *library=getenv("LSC_SC1_DRIVER_LIBRARY");
            if(!library || setenv("DYLD_INSERT_LIBRARIES",library,1)) _exit(124);
            char *args[]={argv[3],argv[4],argv[5],NULL}; execv(argv[3],args); _exit(121);
        }
        int status=0;
        while(waitpid(child,&status,0)<0) if(errno!=EINTR) return 125;
        return WIFEXITED(status) ? WEXITSTATUS(status) : 126;
    }
    if (!strcmp(argv[1], "hop")) {
        if (argc != 5) return 91;
        int depth = atoi(argv[4]); if (depth < 1 || depth > 10) return 92;
        const char *tokens = getenv("__LSC_CONTAIN"); if (!tokens || !*tokens) return 93;
        char name[32]; snprintf(name, sizeof(name), "tokens-%d", 10-depth);
        mark(argv[3], name, tokens);
        /* Deliberate test-only loss of Layer 1: permit a further real token
           ancestor despite the documented two-live-slot nesting limit. */
        kern_return_t kr = task_set_exception_ports(mach_task_self(), 0x210, MACH_PORT_NULL, EXCEPTION_DEFAULT, 5);
        if (kr != KERN_SUCCESS) return 94;
        char next[32]; snprintf(next, sizeof(next), "%d", depth-1);
        char *args[] = {argv[2], argv[3], next, NULL};
        execv(argv[2], args); return 95;
    }
    if (argc != 3) return 96;
    const char *dir = argv[2];
    if (!strcmp(argv[1], "natural") || !strcmp(argv[1], "escape")) {
        pid_t pid = fork(); if (pid < 0) return 97;
        if (pid != 0) {
            if (!strcmp(argv[1], "natural")) return 0;
            for (;;) pause();
        }
        alarm(15);
        if (setsid() < 0) _exit(98);
        uint64_t identity[7]={0};
        if(proc_pidinfo(getpid(),17,1,identity,sizeof(identity))!=(int)sizeof(identity)) _exit(122);
        char record[96]; snprintf(record,sizeof(record),"%d %llu",getpid(),(unsigned long long)identity[2]);
        mark(dir, "ready", record);
        if (!strcmp(argv[1], "natural")) {
            while (!exists(dir, "release")) usleep(1000);
            mark(dir, "exited", "natural exit");
        } else {
            usleep(3000000);
            mark(dir, "escaped", "survived cancellation");
        }
        _exit(0);
    }
    return 99;
}
"#;

fn natural_source(helper: &Path) -> String {
    format!(
        r#"{COMMON}
fn main[args, proc, fs, clock, log]() -> null | IoError:
  dir = args.list().get(0) ?: ""
  p <= proc.start("{}", args: ["natural", dir], contain: .tracked)
  child = p!
  _ <= child.wait()
  up <= appears(dir + "/ready")
  if not up: return InvalidError(message: "grandchild never became ready")
  first <= child.waitTree(timeout_ms: 50)
  if not (first is TimedOutError): return InvalidError(message: "live grandchild appeared settled")
  await fs.writeText(dir + "/release", "go")!
  settled <= child.waitTree(timeout_ms: 5000)
  observed = clock.nowMs()
  settled!
  info <= fs.info(dir + "/exited")
  lag = observed.sub(info!.modifiedMs, saturate)
  if lag < -20 or lag > 200: return InvalidError(message: f'natural exit observed after ${{lag}} ms')
  log("natural grandchild settled within 200 ms")
  null
"#,
        helper.display()
    )
}

fn zombie_source(helper: &Path) -> String {
    format!(
        r#"
fn main[proc, log]() -> null | IoError:
  p <= proc.start("/usr/bin/true", args: [], group: true, contain: .tracked)
  child = p!
  status <= child.wait(timeout_ms: 5000)
  if status! != 0: return InvalidError(message: "group leader failed")
  state <= proc.output("{}", args: ["state", f'${{child.pid}}'], timeout_ms: 5000)
  observed = state!
  if observed.status != 0 or observed.stdout.textLossy().trim() != "5":
    return InvalidError(message: "native sysctl did not prove unreaped SZOMB")
  await child.waitTree(timeout_ms: 200)!
  // The Process is still held here, so passing cannot be explained by its
  // release having reaped the leader before the tree check.
  log(f'unreaped zombie ${{child.pid}} did not block waitTree')
  null
"#,
        helper.display()
    )
}

fn hop_source(helper: &Path) -> String {
    format!(
        r#"
fn main[args, proc]() -> null | IoError:
  words = args.list()
  dir = words.get(0) ?: ""
  depth = words.get(1) ?: ""
  if depth == "0": return null
  own = args.executable() ?: ""
  p <= proc.start("{}", args: ["hop", own, dir, depth], env: [], inherit: false, contain: .tracked)
  child = p!
  status <= child.wait(timeout_ms: 20000)
  if status! != 0: return InvalidError(message: "token ancestry intermediary failed")
  await child.waitTree(timeout_ms: 5000)!
  null
"#,
        helper.display()
    )
}

fn confined_source() -> String {
    r#"
fn main[args, proc, log]() -> null | IoError:
  marker = args.list().get(0) ?: ""
  started <= proc.start("/bin/sh", args: ["-c", "echo wrongly-started > " + marker], contain: .tracked)
  if started is UnsupportedError:
    log("tracked start failed closed")
    return null
  if started is IoError: return started
  _ <= started.wait()
  InvalidError(message: "confined parent started a tracked child")
"#
    .to_owned()
}

fn confiner_source() -> String {
    r#"
fn main[args, proc, stdio]() -> null | IoError:
  words = args.list()
  inner = words.get(0) ?: ""
  marker = words.get(1) ?: ""
  // Exercise the production Seatbelt profile even with whole fs.read:
  // it grants some process facts but not complete process enumeration.
  // Strict confinement must never fall back without this added profile.
  // Keep writes so the marker is meaningful if the child wrongly runs.
  grants = proc.grantsOf(["proc", "fs.read", "fs.write", "args", "log"], best_effort: false)!
  p <= proc.start(inner, args: [marker], confine: grants, stdout: stdio.output, stderr: stdio.error)
  child = p!
  waited <= child.wait(timeout_ms: 10000)
  status = waited!
  if status != 0: return InvalidError(message: f'confined fixture exited with status ${status}; see inner stderr')
  null
"#
    .to_owned()
}

fn cancellation_source(helper: &Path, immediate: bool) -> String {
    let mut source = format!(
        r#"{COMMON}
fn hold[proc, fs, clock](dir: str) waits -> null | IoError:
  p <= proc.start("{}", args: ["escape", dir], contain: .tracked)
  child = p!
  up <= appears(dir + "/ready")
  if not up: return InvalidError(message: "escapee never became ready")
  await fs.writeText(dir + "/held", "ready")!
  _ <= child.wait()
  null

fn sibling[fs, clock](path: str, done: str) waits -> int | IoError:
  let count = 0
  let previous = clock.monoMs()
  while count < 10000:
    await clock.sleepMs(2)
    now_at = clock.monoMs()
    if now_at.sub(previous, saturate) > 200:
      return InvalidError(message: "cancellation stalled a timer/I/O sibling over 200 ms")
    now previous = now_at
    await fs.writeText(path, "io")!
    read <= fs.readTextStrict(path)
    if read! != "io": return InvalidError(message: "sibling I/O lost")
    if count == 0: await fs.writeText(path + ".ready", "ready")!
    now count = count.add(1, saturate)
    finished <= fs.exists(done)
    if finished!: return count
  InvalidError(message: "cancellation completion handshake never arrived")

fn main[args, proc, fs, clock, task, log]() -> null | IoError:
  dir = args.list().get(0) ?: ""
"#,
        helper.display()
    );
    if immediate {
        source.push_str(
            r#"  result <= within(ms: 200, hold(dir))
  if not (result is TimedOutError): return InvalidError(message: "within did not time out")
  ready <= fs.exists(dir + "/held")
  if not ready!: return InvalidError(message: "timeout occurred before the tree was ready")
  // No post-cancel timer/task turn: returning immediately exercises end's
  // settleGraces + drainDarwinContainReaper before process exit.
  log("immediate exit after timeout")
  null
"#,
        );
    } else {
        source.push_str("  tasks.all:\n");
        for index in 0..50 {
            source.push_str(&format!(
                "    h{index} = task sibling(dir + \"/io-{index}\", dir + \"/cancelled\")\n"
            ));
        }
        for index in 0..50 {
            source.push_str(&format!("    ready{index} <= appears(dir + \"/io-{index}.ready\")\n    if not ready{index}: return InvalidError(message: \"sibling never began timer/I/O\")\n"));
        }
        source.push_str(
            r#"    held = task hold(dir)
    up <= appears(dir + "/held")
    if not up: return InvalidError(message: "tree did not become ready")
    cancelled <= held.cancel()
    if not (cancelled is CancelledError): return InvalidError(message: "task was not cancelled")
    await fs.writeText(dir + "/cancelled", "done")!
"#,
        );
        for index in 0..50 {
            source.push_str(&format!("    n{index} <= h{index}\n    if n{index}! <= 0: return InvalidError(message: \"sibling incomplete\")\n"));
        }
        source.push_str("  log(\"50 timer/I/O tasks completed alongside cancellation\")\n  null\n");
    }
    source
}

fn inventory_source() -> String {
    format!(
        r#"{COMMON}
fn cycle[proc]() waits -> null | IoError:
  p <= proc.start("/bin/sleep", args: ["10"], contain: .tracked)
  child = p!
  now child.killTree(force: true)!
  await child.waitTree(timeout_ms: 5000)!
  _ <= child.wait()
  null

fn main[args, proc, fs, clock, log]() -> null | IoError:
  dir = args.list().get(0) ?: ""
  let i = 0
  while i < 20:
    await cycle()!
    now i = i.add(1, saturate)
  log("baseline")
  ready <= appears(dir + "/go")
  if not ready: return InvalidError(message: "inventory handshake missing")
  now i = 0
  while i < 100:
    await cycle()!
    now i = i.add(1, saturate)
  log("after")
  done <= appears(dir + "/finish")
  if not done: return InvalidError(message: "inventory finish missing")
  null
"#
    )
}

// This library observes its OWN task's complete port namespace. It never
// uses task_for_pid. mach_port_names' OOL mappings and every temporary
// allocation are released before publishing each snapshot. Count urefs as
// well as names: leaking another reference to an existing name must fail.
const INVENTORY_LIBRARY: &str = r#"
#include <mach/mach.h>
#include <pthread.h>
#include <unistd.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static void *inventory(void *unused) {
    (void)unused;
    const char *dir = getenv("LSC_SC1_PORT_DIR"); if (!dir) _exit(100);
    const char *stages[] = {"baseline", "after"};
    for (int stage=0; stage<2; ++stage) {
        char request[4096], output[4096], temporary[4096];
        snprintf(request, sizeof(request), "%s/%s.request", dir, stages[stage]);
        snprintf(output, sizeof(output), "%s/%s.ports", dir, stages[stage]);
        snprintf(temporary, sizeof(temporary), "%s/%s.tmp", dir, stages[stage]);
        int tries=0; while (access(request,F_OK)) { if (++tries>30000) _exit(101); usleep(1000); }
        mach_port_name_array_t names=NULL; mach_port_type_array_t types=NULL;
        mach_msg_type_number_t nc=0,tc=0;
        kern_return_t kr=mach_port_names(mach_task_self(),&names,&nc,&types,&tc);
        if (kr || nc!=tc) _exit(102);
        unsigned long long counts[5]={0}, refs[5]={0};
        const mach_port_right_t rights[]={MACH_PORT_RIGHT_SEND,MACH_PORT_RIGHT_RECEIVE,
            MACH_PORT_RIGHT_SEND_ONCE,MACH_PORT_RIGHT_PORT_SET,MACH_PORT_RIGHT_DEAD_NAME};
        const mach_port_type_t masks[]={MACH_PORT_TYPE_SEND,MACH_PORT_TYPE_RECEIVE,
            MACH_PORT_TYPE_SEND_ONCE,MACH_PORT_TYPE_PORT_SET,MACH_PORT_TYPE_DEAD_NAME};
        for (mach_msg_type_number_t i=0;i<nc;i++) for(int j=0;j<5;j++) if(types[i]&masks[j]) {
            mach_port_urefs_t value=0;
            if(mach_port_get_refs(mach_task_self(),names[i],rights[j],&value)) _exit(103);
            counts[j]++; refs[j]+=value;
        }
        if(vm_deallocate(mach_task_self(),(vm_address_t)names,nc*sizeof(*names))) _exit(104);
        if(vm_deallocate(mach_task_self(),(vm_address_t)types,tc*sizeof(*types))) _exit(105);
        FILE *f=fopen(temporary,"w"); if(!f) _exit(106);
        for(int j=0;j<5;j++) fprintf(f,"%llu %llu\n",counts[j],refs[j]);
        if(fclose(f)||rename(temporary,output)) _exit(107);
    }
    // Keep this observer's thread and its own Mach rights identical in
    // both snapshots; do not return until the tested process exits.
    for (;;) pause();
    return NULL;
}
__attribute__((constructor)) static void start_inventory(void) {
    pthread_t thread;
    if(pthread_create(&thread,NULL,inventory,NULL)) _exit(108);
    if(pthread_detach(thread)) _exit(109);
}
"#;

/// Linux qualification compiles the exact public-API drivers for Darwin;
/// this is compile evidence only, never a claim of live kernel coverage.
#[cfg(target_os = "linux")]
#[test]
fn sc1_darwin_drivers_cross_compile() {
    let dir = fresh("cross");
    let helper = dir.join("native-helper");
    for (name, source) in [
        ("natural", natural_source(&helper)),
        ("zombie", zombie_source(&helper)),
        ("ancestors", hop_source(&helper)),
        ("confined", confined_source()),
        ("confiner", confiner_source()),
        ("cancellation", cancellation_source(&helper, false)),
        ("immediate", cancellation_source(&helper, true)),
        ("inventory", inventory_source()),
    ] {
        built(&dir, name, &source, Some("arm64-macos"));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn natural_grandchild_exit_is_observed_within_200_ms() {
    let dir = fresh("natural");
    let helper = native(&dir, "native-helper", NATIVE_HELPER, false);
    let exe = built(&dir, "driver", &natural_source(&helper), None);
    succeeds(&Run::start(command(&exe, &[&dir])).finish(), "natural grandchild settled within 200 ms\n");
}

#[cfg(target_os = "macos")]
#[test]
fn unreaped_zombie_does_not_block_tree_settlement() {
    let dir = fresh("zombie");
    let helper = native(&dir, "native-helper", NATIVE_HELPER, false);
    let exe = built(&dir, "driver", &zombie_source(&helper), None);
    let out = Run::start(command(&exe, &[])).finish();
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(
        stdout.starts_with("unreaped zombie ") && stdout.ends_with(" did not block waitTree\n"),
        "{stdout:?}"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn ten_real_token_ancestors_retain_exactly_the_newest_eight_in_order() {
    let dir = fresh("ancestors");
    let helper = native(&dir, "native-helper", NATIVE_HELPER, false);
    let exe = built(&dir, "driver", &hop_source(&helper), None);
    let mut cmd = command(&exe, &[&dir]);
    cmd.arg("10").env_remove("__LSC_CONTAIN");
    succeeds(&Run::start(cmd).finish(), "");
    let mut generated = Vec::new();
    for depth in 0..10 {
        let tokens = std::fs::read_to_string(dir.join(format!("tokens-{depth}"))).unwrap();
        let parts: Vec<_> = tokens.split(',').map(str::to_string).collect();
        assert_eq!(parts.len(), (depth + 1).min(8), "ancestor {depth}: {tokens}");
        let newest = parts.last().unwrap();
        assert!(
            newest.len() == 16 && newest.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "{tokens}"
        );
        assert!(!generated.contains(newest), "runtime reused an ancestor token");
        generated.push(newest.clone());
        assert_eq!(
            parts,
            generated[generated.len().saturating_sub(8)..],
            "ancestor {depth} reordered or retained stale tokens"
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "Requires a host permitting the LightScript Seatbelt test profile; managed PR jobs deny sandbox_apply"]
fn confined_parent_refuses_tracked_start_before_running_child() {
    let dir = fresh("confined");
    let inner = built(&dir, "inner", &confined_source(), None);
    let outer = built(&dir, "outer", &confiner_source(), None);
    let marker = dir.join("must-not-exist");
    // Forwarded output proves the intended UnsupportedError branch ran;
    // an unexpected inner error is retained in the native failure report.
    succeeds(&Run::start(command(&outer, &[&inner, &marker])).finish(), "tracked start failed closed\n");
    assert!(!marker.exists(), "a refused confined start executed the shell");
}

#[cfg(target_os = "macos")]
#[test]
fn cross_uid_pid1_identity_state_and_exit_watch_are_read_only() {
    let dir = fresh("cross-uid");
    let helper = native(&dir, "native-helper", NATIVE_HELPER, false);
    let mut cmd = Command::new(&helper);
    cmd.arg("pid1");
    succeeds(&Run::start(cmd).finish(), "cross-uid pid1 identity/state/NOTE_EXIT registered; no signals\n");
}

#[cfg(target_os = "macos")]
#[test]
fn cancellation_preserves_50_concurrent_timer_and_io_tasks() {
    let dir = fresh("cancel");
    let helper = native(&dir, "native-helper", NATIVE_HELPER, false);
    let exe = built(&dir, "driver", &cancellation_source(&helper, false), None);
    succeeds(
        &Run::start(command(&exe, &[&dir])).finish(),
        "50 timer/I/O tasks completed alongside cancellation\n",
    );
    assert_no_escape(&dir);
}

#[cfg(target_os = "macos")]
#[test]
fn immediate_exit_after_within_timeout_finishes_tree_cleanup() {
    let dir = fresh("immediate");
    let helper = native(&dir, "native-helper", NATIVE_HELPER, false);
    let exe = built(&dir, "driver", &cancellation_source(&helper, true), None);
    succeeds(
        &Run::start(command(&exe, &[&dir])).finish_after(|| assert_gone(&dir)),
        "immediate exit after timeout\n",
    );
    assert_no_escape(&dir);
}

fn assert_gone(dir: &Path) {
    let mut gone = Command::new(dir.join("native-helper"));
    gone.arg("gone").arg(dir);
    succeeds(&Run::start(gone).finish(), "");
}

fn assert_no_escape(dir: &Path) {
    assert_gone(dir);
    // Observe the escapee's entire marker deadline after the program has
    // exited. Its finite alarm also handles regressions and failed asserts.
    let began = Instant::now();
    while began.elapsed() < Duration::from_millis(3500) {
        assert!(!dir.join("escaped").exists(), "setsid grandchild outlived cancellation/shutdown");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!dir.join("escaped").exists());
}

fn appears(path: &Path) {
    let began = Instant::now();
    while !path.exists() {
        assert!(began.elapsed() < Duration::from_secs(5), "{} never appeared", path.display());
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn repeated_start_kill_wait_release_leaks_zero_mach_names_or_urefs() {
    let dir = fresh("ports");
    let library = native(&dir, "inventory", INVENTORY_LIBRARY, true);
    let exe = built(&dir, "driver", &inventory_source(), None);
    let mut cmd = command(&exe, &[&dir]);
    cmd.env("DYLD_INSERT_LIBRARIES", &library).env("LSC_SC1_PORT_DIR", &dir);
    let mut run = Run::start(cmd);
    assert_eq!(run.line(), "baseline");
    std::fs::write(dir.join("baseline.request"), "snapshot").unwrap();
    appears(&dir.join("baseline.ports"));
    let before = std::fs::read_to_string(dir.join("baseline.ports")).unwrap();
    assert_eq!(before.lines().count(), 5, "all five Mach right categories must be inventoried");
    std::fs::write(dir.join("go"), "go").unwrap();
    assert_eq!(run.line(), "after");
    std::fs::write(dir.join("after.request"), "snapshot").unwrap();
    appears(&dir.join("after.ports"));
    let after = std::fs::read_to_string(dir.join("after.ports")).unwrap();
    std::fs::write(dir.join("finish"), "done").unwrap();
    succeeds(&run.finish(), "baseline\nafter\n");
    assert_eq!(
        before, after,
        "100 start/killTree/waitTree/release cycles leaked Mach names or user references (send/receive/send-once/set/dead-name)"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn own_task_slot_inspection_reports_live_masks_and_ignores_dead_rights() {
    let dir = fresh("slots");
    let helper = native(&dir, "native-helper", NATIVE_HELPER, false);
    let library = native(&dir, "inventory", INVENTORY_LIBRARY, true);
    let exe = built(
        &dir,
        "driver",
        &format!(
            r#"{COMMON}
fn main[args, proc, fs, clock, log]() -> null | IoError:
  dir = args.list().get(0) ?: ""
  expected = args.list().get(1) ?: ""
  // Warm the ABI probe, task-self right and filesystem worker before
  // inventory; the measured repeated queries must add zero user refs.
  let i = 0
  while i < 20:
    slots = proc.containSlots()!
    if f'${{slots}}' != expected:
      return InvalidError(message: f'warm slot mask: expected ${{expected}}, observed ${{slots}}')
    now i = i.add(1, saturate)
  _ <= fs.exists(dir + "/unused")
  log("baseline")
  ready <= appears(dir + "/go")
  if not ready: return InvalidError(message: "missing slot inventory handshake")
  now i = 0
  while i < 100:
    slots = proc.containSlots()!
    if f'${{slots}}' != expected:
      return InvalidError(message: f'live/dead slot mask: expected ${{expected}}, observed ${{slots}}')
    now i = i.add(1, saturate)
  log("after")
  done <= appears(dir + "/finish")
  if not done: return InvalidError(message: "missing slot inventory finish")
  null
"#
        ),
        None,
    );
    for (flags, expected) in
        [(0, 0), (0x200, 0x200), (0x10, 0x10), (0x210, 0x210), (0x600, 0), (0x410, 0), (0x610, 0)]
    {
        let case = dir.join(format!("mask-{flags:x}"));
        std::fs::create_dir_all(&case).unwrap();
        let mut cmd = Command::new(&helper);
        cmd.arg("slots")
            .arg(format!("{flags:#x}"))
            .arg(&exe)
            .arg(&case)
            .arg(expected.to_string())
            .env_remove("DYLD_INSERT_LIBRARIES")
            .env("LSC_SC1_DRIVER_LIBRARY", &library)
            .env("LSC_SC1_PORT_DIR", &case);
        let mut run = Run::start(cmd);
        assert_eq!(run.line(), "baseline", "mask {flags:#x}");
        std::fs::write(case.join("baseline.request"), "snapshot").unwrap();
        appears(&case.join("baseline.ports"));
        let before = std::fs::read_to_string(case.join("baseline.ports")).unwrap();
        std::fs::write(case.join("go"), "go").unwrap();
        assert_eq!(run.line(), "after", "mask {flags:#x}");
        std::fs::write(case.join("after.request"), "snapshot").unwrap();
        appears(&case.join("after.ports"));
        let after = std::fs::read_to_string(case.join("after.ports")).unwrap();
        std::fs::write(case.join("finish"), "finish").unwrap();
        let out = run.finish();
        succeeds(&out, "baseline\nafter\n");
        assert!(out.stderr.is_empty(), "slot mask {flags:#x}: {}", text(&out.stderr));
        assert_eq!(before, after, "mask {flags:#x}: repeated own-slot queries leaked Mach names/urefs");
    }
}
