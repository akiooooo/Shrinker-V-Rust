use std::os::windows::ffi::OsStringExt;
use std::{
    cell::RefCell,
    ffi::{c_void, OsString},
    io::{BufRead, BufReader, Write},
    process::ChildStdin,
    sync::mpsc::{self, Receiver},
    thread,
};
type H = isize;
type L = isize;
const COMMAND: u32 = 0x111;
#[link(name = "user32")]
extern "system" {
    fn DialogBoxParamW(
        h: H,
        template: *const u16,
        parent: H,
        proc: extern "system" fn(H, u32, usize, L) -> L,
        arg: L,
    ) -> L;
    fn EndDialog(h: H, v: L) -> i32;
    fn GetDlgItem(h: H, id: i32) -> H;
    fn SetDlgItemTextW(h: H, id: i32, text: *const u16) -> i32;
    fn GetDlgItemTextW(h: H, id: i32, out: *mut u16, n: i32) -> u32;
    fn GetWindowTextLengthW(h: H) -> i32;
    fn IsDlgButtonChecked(h: H, id: i32) -> u32;
    fn CheckDlgButton(h: H, id: i32, v: u32) -> i32;
    fn EnableWindow(h: H, v: i32) -> i32;
    fn SendMessageW(h: H, msg: u32, w: usize, l: L) -> L;
    fn MessageBoxW(h: H, msg: *const u16, title: *const u16, flags: u32) -> i32;
    fn SetTimer(h: H, id: usize, ms: u32, proc: usize) -> usize;
    fn KillTimer(h: H, id: usize) -> i32;
    fn LoadIconW(h: H, id: *const u16) -> H;
    fn SetProcessDPIAware() -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(n: *const u16) -> H;
}
#[repr(C)]
struct Browse {
    owner: H,
    root: *mut c_void,
    name: *mut u16,
    title: *const u16,
    flags: u32,
    callback: usize,
    param: L,
    image: i32,
}
#[link(name = "shell32")]
extern "system" {
    fn SHBrowseForFolderW(info: *mut Browse) -> *mut c_void;
    fn SHGetPathFromIDListW(p: *mut c_void, out: *mut u16) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn OleInitialize(p: *mut c_void) -> i32;
    fn OleUninitialize();
    fn CoTaskMemFree(p: *mut c_void);
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn set(h: H, id: i32, s: &str) {
    unsafe {
        SetDlgItemTextW(h, id, wide(s).as_ptr());
    }
}
fn value(h: H, id: i32) -> OsString {
    unsafe {
        let n = GetWindowTextLengthW(GetDlgItem(h, id)) + 1;
        let mut v = vec![0; n as usize];
        let n = GetDlgItemTextW(h, id, v.as_mut_ptr(), n);
        OsString::from_wide(&v[..n as usize])
    }
}
fn checked(h: H, id: i32) -> bool {
    unsafe { IsDlgButtonChecked(h, id) == 1 }
}
fn enable(h: H, id: i32, enabled: bool) {
    unsafe {
        EnableWindow(GetDlgItem(h, id), enabled as i32);
    }
}
fn msg(h: H, s: &str, f: u32) -> i32 {
    unsafe {
        MessageBoxW(
            h,
            wide(s).as_ptr(),
            wide("Shrinker V by akiooo").as_ptr(),
            f,
        )
    }
}
fn browse(h: H, id: i32) {
    unsafe {
        let mut out = [0; 260];
        let mut display = [0; 260];
        let title = wide("Выберите папку");
        let mut b = Browse {
            owner: h,
            root: std::ptr::null_mut(),
            name: display.as_mut_ptr(),
            title: title.as_ptr(),
            flags: 0x41,
            callback: 0,
            param: 0,
            image: 0,
        };
        let p = SHBrowseForFolderW(&mut b);
        if !p.is_null() {
            if SHGetPathFromIDListW(p, out.as_mut_ptr()) != 0 {
                SetDlgItemTextW(h, id, out.as_ptr());
            }
            CoTaskMemFree(p);
        }
    }
}
enum Event {
    Line(String),
    Done(i32),
}
struct Job {
    rx: Receiver<Event>,
    cancel: ChildStdin,
}
thread_local! {static ACTIVE:RefCell<Option<Job>>=const {RefCell::new(None)};}
fn busy() -> bool {
    ACTIVE.with(|a| a.borrow().is_some())
}
fn controls(h: H, running: bool) {
    for id in (201..=207).chain(211..=212).chain(220..=231).chain([214]) {
        enable(h, id, !running);
    }
    enable(h, 213, running);
    if !running {
        enable(h, 204, !checked(h, 223));
        for id in [202, 212] {
            enable(h, id, !checked(h, 230));
        }
    }
}
fn start(h: H) {
    if busy() {
        return;
    }
    let input = value(h, 201);
    let inplace = checked(h, 230);
    let output = if inplace {
        input.clone()
    } else {
        value(h, 202)
    };
    if input.is_empty() || output.is_empty() {
        msg(h, "Укажите источник и папку результата.", 48);
        return;
    }
    if inplace && msg(h, "Изменить исходные архивы на диске?", 0x134) != 6
    {
        return;
    }
    let mut args = vec![input, output];
    for (id, flag) in [
        (203, "--factor"),
        (204, "--npc-factor"),
        (206, "--min-size"),
        (207, "--threads"),
    ] {
        if id == 204 && checked(h, 223) {
            continue;
        }
        let val = value(h, id);
        if !val.to_string_lossy().parse::<u16>().is_ok_and(|n| n > 0) {
            msg(h, "Укажите положительные числовые значения.", 48);
            return;
        }
        args.extend([OsString::from(flag), val]);
    }
    for (id, on, flag) in [
        (220, true, "--gray"),
        (223, true, "--keep-npcs"),
        (225, false, "--replace-audio"),
        (226, false, "--replace-video"),
        (227, false, "--replace-effects"),
        (228, false, "--process-weapons"),
        (229, true, "--remove-map"),
        (230, true, "--in-place"),
        (231, true, "--verbose"),
    ] {
        if checked(h, id) == on {
            args.push(flag.into());
        }
    }
    let mut child = match super::spawn(&args) {
        Ok(v) => v,
        Err(e) => {
            msg(h, &e.to_string(), 16);
            return;
        }
    };
    let cancel = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::sync_channel(1024);
    let err = child.stderr.take().unwrap();
    let messages = tx.clone();
    thread::spawn(move || {
        for line in BufReader::new(err).lines().map_while(Result::ok) {
            let _ = messages.send(Event::Line(line));
        }
    });
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = tx.send(Event::Line(line));
        }
        let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(1);

        let _ = tx.send(Event::Done(code));
    });
    ACTIVE.with(|a| *a.borrow_mut() = Some(Job { rx, cancel }));
    controls(h, true);
    set(h, 208, "");
    set(h, 209, "Обработка…");
    unsafe {
        SetTimer(h, 1, 75, 0);
    }
}
fn stop(h: H) {
    ACTIVE.with(|a| {
        if let Some(j) = a.borrow_mut().as_mut() {
            let _ = j.cancel.write_all(b"cancel\n");
        }
    });
    enable(h, 213, false);
    set(h, 209, "Остановка…");
}
fn update(h: H) {
    let mut text = String::new();
    let mut done = None;
    ACTIVE.with(|a| {
        if let Some(j) = a.borrow().as_ref() {
            for e in j.rx.try_iter().take(1024) {
                match e {
                    Event::Done(code) => done = Some(code),
                    Event::Line(line) => {
                        text.push_str(&line);
                        text.push_str("\r\n");
                    }
                }
            }
        }
    });
    if !text.is_empty() {
        unsafe {
            let log = GetDlgItem(h, 208);
            if GetWindowTextLengthW(log) > 60000 {
                set(h, 208, "");
            }
            SendMessageW(log, 0xb1, usize::MAX, -1);
            SendMessageW(log, 0xc2, 0, wide(&text).as_ptr() as L);
        }
    }
    if let Some(code) = done {
        ACTIVE.with(|a| {
            a.borrow_mut().take();
        });
        unsafe {
            KillTimer(h, 1);
        }
        controls(h, false);
        set(
            h,
            209,
            match code {
                0 => "Готово",
                3 => "Отменено",
                _ => "Ошибка — см. журнал",
            },
        );
    }
}
extern "system" fn proc(h: H, m: u32, w: usize, _: L) -> L {
    match m {
        0x110 => {
            unsafe {
                let icon = LoadIconW(
                    GetModuleHandleW(std::ptr::null()),
                    std::ptr::without_provenance(1),
                );
                SendMessageW(h, 0x80, 1, icon);
                SendMessageW(h, 0x80, 0, icon);
            }
            for id in [203, 204] {
                set(h, id, "8");
            }
            set(h, 206, "4");
            set(
                h,
                207,
                &thread::available_parallelism()
                    .map_or(1, |n| n.get())
                    .to_string(),
            );
            for id in [225, 226, 227, 228] {
                unsafe {
                    CheckDlgButton(h, id, 1);
                }
            }
            controls(h, false);
            1
        }
        COMMAND => {
            match w & 65535 {
                211 => browse(h, 201),
                212 => browse(h, 202),
                213 => stop(h),
                214 => start(h),
                223 | 230 => controls(h, busy()),
                2 => {
                    if !busy() {
                        unsafe {
                            EndDialog(h, 0);
                        }
                    }
                }
                _ => return 0,
            }
            1
        }
        0x113 => {
            update(h);
            1
        }
        0x10 => {
            if busy() {
                if msg(h, "Остановить обработку?", 0x24) == 6 {
                    stop(h);
                }
            } else {
                unsafe {
                    EndDialog(h, 0);
                }
            }
            1
        }
        _ => 0,
    }
}
pub fn run() {
    unsafe {
        SetProcessDPIAware();
        let initialized = OleInitialize(std::ptr::null_mut()) >= 0;
        if DialogBoxParamW(
            GetModuleHandleW(std::ptr::null()),
            101 as *const u16,
            0,
            proc,
            0,
        ) == -1
        {
            msg(0, &std::io::Error::last_os_error().to_string(), 16);
        }
        if initialized {
            OleUninitialize();
        }
    }
}
