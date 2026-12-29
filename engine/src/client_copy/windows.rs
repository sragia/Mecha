//! Windows has no documented `fork`, but its kernel copies processes, with memory that is shared
//! until one of them writes to it. `RtlCloneUserProcess` is the entry to that in ntdll.
use std::ffi::c_void;
use std::io::{Error, Result};
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};

type Handle = *mut c_void;

const CREATE_SUSPENDED: u32 = 1;
const INHERIT_HANDLES: u32 = 2;
/// What `RtlCloneUserProcess` returns in the copy.
const STATUS_PROCESS_CLONED: i32 = 0x129;
const HANDLE_FLAG_INHERIT: u32 = 1;
const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
const STD_ERROR_HANDLE: u32 = -12i32 as u32;
const JOB_EXTENDED_LIMITS: i32 = 9;
const JOB_KILL_ON_CLOSE: u32 = 0x2000;
const WAIT_OBJECT_0: u32 = 0;
const MEM_COMMIT: u32 = 0x1000;
const MEM_RESERVE: u32 = 0x2000;
const MEM_FREE: u32 = 0x10000;
const MEM_MAPPED: u32 = 0x40000;
const PAGE_READONLY: u32 = 2;
const PAGE_READWRITE: u32 = 4;

/// `RTL_USER_PROCESS_INFORMATION`.
#[repr(C)]
struct ProcessInformation {
    length: u32,
    process: Handle,
    thread: Handle,
    client_id: [usize; 2],
    image_information: [u64; 8],
}

/// `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`.
#[repr(C)]
struct JobLimits {
    times: [i64; 2],
    flags: u32,
    working_set: [usize; 2],
    active_processes: u32,
    affinity: usize,
    classes: [u32; 2],
    io_counters: [u64; 6],
    memory: [usize; 4],
}

/// `MEMORY_BASIC_INFORMATION`.
#[repr(C)]
struct MemoryInformation {
    base: usize,
    allocation: usize,
    allocation_protection: u32,
    partition: u16,
    size: usize,
    state: u32,
    protection: u32,
    kind: u32,
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn RtlCloneUserProcess(
        flags: u32,
        process_security: *const c_void,
        thread_security: *const c_void,
        debug_port: Handle,
        information: *mut ProcessInformation,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
    fn CreateJobObjectW(security: *const c_void, name: *const u16) -> Handle;
    fn GetCurrentProcess() -> Handle;
    fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
    fn GetProcessHandleCount(process: Handle, count: *mut u32) -> i32;
    fn K32GetMappedFileNameW(process: Handle, at: usize, name: *mut u16, size: u32) -> u32;
    fn ResumeThread(thread: Handle) -> u32;
    fn SetHandleInformation(handle: Handle, mask: u32, flags: u32) -> i32;
    fn SetInformationJobObject(job: Handle, class: i32, data: *const c_void, size: u32) -> i32;
    fn SetStdHandle(which: u32, handle: Handle) -> i32;
    fn TerminateProcess(process: Handle, code: u32) -> i32;
    fn VirtualAlloc(at: usize, size: usize, kind: u32, protection: u32) -> usize;
    fn VirtualQuery(at: usize, information: *mut MemoryInformation, size: usize) -> usize;
    fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
}

/// Ends the copies when this process ends, however it does.
pub(super) struct Group {
    job: OwnedHandle,
    tables: Vec<SystemTable>,
}

impl Group {
    pub(super) fn new() -> Result<Self> {
        inherit_open_handles();
        // SAFETY: plain calls; the job is owned from here on. Its handle is not inherited, or
        // the copies would keep it open.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(job);
            let mut limits: JobLimits = std::mem::zeroed();
            limits.flags = JOB_KILL_ON_CLOSE;
            let size = size_of::<JobLimits>() as u32;
            let data = (&raw const limits).cast();
            check(SetInformationJobObject(
                job.as_raw_handle(),
                JOB_EXTENDED_LIMITS,
                data,
                size,
            ))?;
            Ok(Self {
                job,
                tables: system_tables(),
            })
        }
    }
}

/// Read-only memory that Windows shares with every process, such as the time zone and the locale.
/// A copy starts without it, and the first library function that reads it would crash there.
struct SystemTable {
    base: usize,
    size: usize,
    /// The parts that are in use, by address.
    parts: Vec<(usize, Vec<u8>)>,
}

impl SystemTable {
    /// Puts the table back where the libraries expect it.
    fn restore(&self) {
        // SAFETY: this only fills addresses that nothing uses.
        unsafe {
            if query(self.base).is_none_or(|memory| memory.state != MEM_FREE)
                || VirtualAlloc(self.base, self.size, MEM_RESERVE, PAGE_READWRITE) != self.base
            {
                return;
            }
            for (at, bytes) in &self.parts {
                if VirtualAlloc(*at, bytes.len(), MEM_COMMIT, PAGE_READWRITE) != 0 {
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), *at as *mut u8, bytes.len());
                }
            }
        }
    }
}

fn query(at: usize) -> Option<MemoryInformation> {
    // SAFETY: writes the structure that it gets.
    unsafe {
        let mut information: MemoryInformation = std::mem::zeroed();
        let size = size_of::<MemoryInformation>();
        (VirtualQuery(at, &mut information, size) != 0).then_some(information)
    }
}

/// Shared memory without a file: files stay mapped in a copy.
fn system_tables() -> Vec<SystemTable> {
    let mut tables: Vec<SystemTable> = Vec::new();
    let mut at = 0;
    while let Some(memory) = query(at) {
        at = memory.base + memory.size;
        if memory.kind != MEM_MAPPED || memory.allocation_protection != PAGE_READONLY {
            continue;
        }
        if tables
            .last()
            .is_none_or(|table| table.base != memory.allocation)
        {
            let mut name = [0; 8];
            // SAFETY: writes at most as much as `name` holds.
            let length = unsafe {
                let size = name.len() as u32;
                K32GetMappedFileNameW(GetCurrentProcess(), memory.base, name.as_mut_ptr(), size)
            };
            if length != 0 {
                continue;
            }
            tables.push(SystemTable {
                base: memory.allocation,
                size: 0,
                parts: Vec::new(),
            });
        }
        if let Some(table) = tables.last_mut() {
            table.size = at - table.base;
            if memory.state == MEM_COMMIT && memory.protection == PAGE_READONLY {
                // SAFETY: these pages can be read, and stay mapped.
                let bytes = unsafe {
                    std::slice::from_raw_parts(memory.base as *const u8, memory.size).to_vec()
                };
                table.parts.push((memory.base, bytes));
            }
        }
    }
    tables
}

/// Libraries keep handles open, for random numbers for example. A copy has the same values in its
/// memory, so it needs the handles too.
fn inherit_open_handles() {
    let mut open = 0;
    // SAFETY: a value that is no handle only makes the call fail.
    unsafe {
        GetProcessHandleCount(GetCurrentProcess(), &mut open);
        let (mut value, mut found) = (4usize, 0);
        // Handles are multiples of 4, with gaps where some were closed.
        while found < open && value < (open as usize + 4096) * 4 {
            let handle = value as Handle;
            found += SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) as u32;
            value += 4;
        }
    }
}

pub(super) struct Process(OwnedHandle);

impl Process {
    pub(super) fn exit_code(&self) -> Option<i32> {
        let mut code = 0;
        // SAFETY: the handle is open as long as `self`.
        unsafe {
            if WaitForSingleObject(self.0.as_raw_handle(), 0) != WAIT_OBJECT_0 {
                return None;
            }
            GetExitCodeProcess(self.0.as_raw_handle(), &mut code);
        }
        Some(code as i32)
    }

    pub(super) fn kill(&self) {
        // SAFETY: as above.
        unsafe { TerminateProcess(self.0.as_raw_handle(), 1) };
    }
}

/// `None` in the copy.
pub(super) fn copy(group: &Group) -> Result<Option<Process>> {
    // SAFETY: ntdll takes the locks of the heap and the loader around the copy. The caller
    // continues in both processes; `end` keeps the copy from returning further than its work.
    unsafe {
        let mut information: ProcessInformation = std::mem::zeroed();
        information.length = size_of::<ProcessInformation>() as u32;
        let status = RtlCloneUserProcess(
            CREATE_SUSPENDED | INHERIT_HANDLES,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            &mut information,
        );
        if status == STATUS_PROCESS_CLONED {
            group.tables.iter().for_each(|table| table.restore());
            return Ok(None);
        }
        if status < 0 {
            return Err(Error::other(format!(
                "Windows did not copy the client: status {status:#x}"
            )));
        }
        let process = Process(OwnedHandle::from_raw_handle(information.process));
        let thread = OwnedHandle::from_raw_handle(information.thread);
        let assigned = check(AssignProcessToJobObject(
            group.job.as_raw_handle(),
            information.process,
        ));
        if let Err(error) = assigned {
            process.kill();
            return Err(error);
        }
        ResumeThread(thread.as_raw_handle());
        Ok(Some(process))
    }
}

pub(super) fn redirect_output(file: std::fs::File) -> Result<()> {
    let handle = file.into_raw_handle();
    // SAFETY: the file stays open until the process ends.
    unsafe {
        check(SetStdHandle(STD_OUTPUT_HANDLE, handle))?;
        check(SetStdHandle(STD_ERROR_HANDLE, handle))
    }
}

pub(super) fn end(code: i32) -> ! {
    // SAFETY: ends this process without running anything else.
    unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
    unreachable!("the process has ended")
}

fn check(succeeded: i32) -> Result<()> {
    if succeeded == 0 {
        return Err(Error::last_os_error());
    }
    Ok(())
}
