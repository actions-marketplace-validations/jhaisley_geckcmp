//! Read the command table out of a running GECK (Windows only).
//!
//! With xNVSE loaded, the GECK's command table holds every script command it knows: vanilla,
//! NVSE, and every NVSE plugin (JIP LN, JohnnyGuitar, ShowOff...). Each entry has the same
//! 0x28-byte layout as the vanilla table in Geck.exe, so reading the live table gives exact
//! opcodes, parameter type ids and compile handlers. Nothing is written to the process.

use crate::{Command, Param};
use anyhow::{bail, Context, Result};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Memory::{
    VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};

struct Process(HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

impl Process {
    fn read(&self, addr: u32, len: usize) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; len];
        let mut got = 0usize;
        let ok = unsafe {
            ReadProcessMemory(
                self.0,
                addr as usize as *const _,
                buf.as_mut_ptr().cast(),
                len,
                &mut got,
            )
        };
        (ok != 0 && got == len).then_some(buf)
    }

    fn u32(&self, addr: u32) -> Option<u32> {
        Some(u32::from_le_bytes(self.read(addr, 4)?.try_into().ok()?))
    }

    fn cstr(&self, addr: u32) -> Option<String> {
        if addr == 0 {
            return None;
        }
        let mut out = Vec::new();
        for chunk in 0..8u32 {
            // read in small chunks so a string near the end of a page still works
            let base = addr.wrapping_add(chunk * 64);
            let bytes = match self.read(base, 64) {
                Some(b) => b,
                None => {
                    // fall back to byte reads at a page boundary
                    let mut v = Vec::new();
                    for i in 0..64 {
                        match self.read(base.wrapping_add(i), 1) {
                            Some(b) => v.push(b[0]),
                            None => break,
                        }
                    }
                    v
                }
            };
            if let Some(end) = bytes.iter().position(|&b| b == 0) {
                out.extend_from_slice(&bytes[..end]);
                return out
                    .iter()
                    .all(|&b| (0x20..0x7F).contains(&b) || b == b'\t' || b == b'\n' || b == b'\r')
                    .then(|| String::from_utf8_lossy(&out).into_owned());
            }
            if bytes.len() < 64 {
                return None;
            }
            out.extend_from_slice(&bytes);
        }
        None
    }
}

/// Open the process for reading its memory and querying its memory map, and nothing more.
fn open(exe: &str, pid: u32) -> Result<Process> {
    let handle =
        unsafe { OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        bail!("cannot open {exe} (pid {pid}) for reading");
    }
    Ok(Process(handle))
}

fn find_pid(exe: &str) -> Result<u32> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
                let name = String::from_utf16_lossy(&e.szExeFile[..len]);
                if name.eq_ignore_ascii_case(exe) {
                    found = Some(e.th32ProcessID);
                    break;
                }
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found.with_context(|| format!("{exe} is not running"))
    }
}

fn read_entry(p: &Process, addr: u32) -> Option<Command> {
    let b = p.read(addr, 0x28)?;
    let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let opcode = u32_at(0x08);
    let name = p.cstr(u32_at(0x00)).unwrap_or_default();
    let short_name = p.cstr(u32_at(0x04)).unwrap_or_default();
    let num_params = u16::from_le_bytes([b[0x12], b[0x13]]) as usize;
    if num_params > 32 || name.len() > 100 {
        return None;
    }
    let params_va = u32_at(0x14);
    let mut params = Vec::with_capacity(num_params);
    for i in 0..num_params {
        let pva = params_va + (i * 12) as u32;
        params.push(Param {
            label: p.u32(pva).and_then(|a| p.cstr(a)).unwrap_or_default(),
            type_id: p.u32(pva + 4)?,
            optional: p.u32(pva + 8)? != 0,
        });
    }
    Some(Command {
        name,
        short_name,
        opcode,
        needs_parent: u16::from_le_bytes([b[0x10], b[0x11]]),
        params,
        parse_va: u32_at(0x1C),
        has_eval: u32_at(0x20) != 0,
        flags: u32_at(0x24),
        parse: Default::default(),
    })
}

/// Read the Begin block table (`count` entries at `va`, the same address as in Geck.exe on disk:
/// the old executable has no ASLR, and xNVSE edits its entries in place) from a running GECK.
pub fn extract_running_blocks(exe: &str, va: u32, count: usize) -> Result<Vec<Command>> {
    let pid = find_pid(exe)?;
    let p = open(exe, pid)?;
    (0..count)
        .map(|i| {
            read_entry(&p, va + (i * 0x28) as u32)
                .with_context(|| format!("unreadable block entry {i} in {exe}"))
        })
        .collect()
}

/// Read the full script command table (opcode 0x1000 and up) from a running GECK.
pub fn extract_running(exe: &str) -> Result<Vec<Command>> {
    let pid = find_pid(exe)?;
    let p = open(exe, pid)?;

    // scan every readable committed region for opcode 0x1000 at +0x08 of an entry, then walk
    // forward while opcodes stay consecutive; the longest run is the live table
    let mut best: Vec<Command> = Vec::new();
    // the whole 32-bit address space: a GECK patched to be large address aware (4GB patch) keeps
    // data above 2GB
    let mut addr: u64 = 0x10000;
    while addr < 0x1_0000_0000 {
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let n = unsafe {
            VirtualQueryEx(
                p.0,
                addr as *const _,
                &mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if n == 0 {
            break;
        }
        let base = mbi.BaseAddress as u64;
        let size = mbi.RegionSize as u64;
        let readable = mbi.State == MEM_COMMIT
            && mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0
            && mbi.Protect != 0;
        if readable && size < 256 << 20 && base + size <= 0x1_0000_0000 {
            if let Some(bytes) = p.read(base as u32, size as usize) {
                let needle = 0x1000u32.to_le_bytes();
                let mut i = 8;
                while i + 4 <= bytes.len() {
                    if bytes[i..i + 4] == needle && (i - 8) % 4 == 0 {
                        let start = (base + i as u64 - 8) as u32;
                        let mut table = Vec::new();
                        let mut a = start;
                        while let Some(cmd) = read_entry(&p, a) {
                            if cmd.opcode != 0x1000 + table.len() as u32 {
                                break;
                            }
                            table.push(cmd);
                            match a.checked_add(0x28) {
                                Some(n) => a = n,
                                None => break,
                            }
                        }
                        if table.len() > best.len() {
                            best = table;
                        }
                    }
                    i += 4;
                }
            }
        }
        addr = base + size;
    }
    if best.len() < 0x280 {
        bail!(
            "no live command table found in {exe} (longest run {} entries); is xNVSE loaded?",
            best.len()
        );
    }
    Ok(best)
}
