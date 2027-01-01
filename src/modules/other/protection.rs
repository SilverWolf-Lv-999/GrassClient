use crate::common::value::ModeValue;
use crate::modules::{Category, ModuleBase, ModuleEvent, ModuleLifecycle};
use std::sync::atomic::{AtomicBool, Ordering};

/// Passed to the relaunched instance so it knows it was created as PPL and
/// should keep this module enabled even if the parent exited before saving.
const PPL_FLAG: &str = "--ppl-protected";

/// Values accepted by `PROC_THREAD_ATTRIBUTE_PROTECTION_LEVEL` when creating
/// the process. The default targets the anti-malware signing tier, the only
/// tier a third-party product can realistically be signed for.
const LEVEL_OPTIONS: &[&str] = &[
    "AntimalwareLight",
    "WinTcbLight",
    "Windows",
    "WindowsLight",
    "LsaLight",
];

static RELAUNCH: AtomicBool = AtomicBool::new(false);

/// Consumed by the window loop to leave this instance after a protected child
/// has been created successfully.
pub(crate) fn take_relaunch() -> bool {
    RELAUNCH.swap(false, Ordering::AcqRel)
}

pub(crate) fn launched_protected() -> bool {
    std::env::args_os().any(|arg| arg.to_str() == Some(PPL_FLAG))
}

pub struct Protection {
    pub(in crate::modules) base: ModuleBase,
    level: ModeValue,
    pub error: Option<String>,
}

impl Protection {
    pub fn new() -> Self {
        let mut base = ModuleBase::new("Protection", Category::Other, false, None);
        let level = base.settings.register(
            "ProtectionLevel",
            "PPL signer level",
            ModeValue::new(LEVEL_OPTIONS),
        );
        Self {
            base,
            level,
            error: None,
        }
    }

    #[cfg(not(test))]
    fn level_id(&self) -> u32 {
        match self.level.get() {
            "WinTcbLight" => 0,
            "Windows" => 1,
            "WindowsLight" => 2,
            "LsaLight" => 4,
            _ => 3,
        }
    }

    /// PPL can only be assigned by the kernel at creation time, so the only
    /// way to protect this process is to start a new instance of ourselves
    /// with `CREATE_PROTECTED_PROCESS`. Windows validates the image signature
    /// and every module loaded into the new process; unsigned or mismatched
    /// builds are rejected by CreateProcessW.
    #[cfg(not(test))]
    fn launch(&self) -> Result<(), String> {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::{
            Foundation::CloseHandle,
            System::Threading::{
                CREATE_PROTECTED_PROCESS, CreateProcessW, DeleteProcThreadAttributeList,
                EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess, GetProcessInformation,
                InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
                PROC_THREAD_ATTRIBUTE_PROTECTION_LEVEL, PROCESS_INFORMATION,
                PROCESS_PROTECTION_LEVEL_INFORMATION, ProcessProtectionLevelInfo, STARTUPINFOEXW,
                UpdateProcThreadAttribute,
            },
        };

        // GetProcessInformation reports PROTECTION_LEVEL_NONE as 0xFFFFFFFE
        // (PROTECTION_LEVEL_WINTCB_LIGHT is 0, so zero is a valid protected
        // value and must not be used as the "unprotected" sentinel).
        const PROTECTION_LEVEL_NONE: u32 = 0xFFFF_FFFE;

        let mut current = PROCESS_PROTECTION_LEVEL_INFORMATION::default();
        unsafe {
            GetProcessInformation(
                GetCurrentProcess(),
                ProcessProtectionLevelInfo,
                (&raw mut current).cast(),
                size_of::<PROCESS_PROTECTION_LEVEL_INFORMATION>() as u32,
            )
        }
        .map_err(|error| format!("PPL query failed (Win32 {})", win32_code(error)))?;
        if current.ProtectionLevel.0 != PROTECTION_LEVEL_NONE {
            return Ok(());
        }

        let exe = std::env::current_exe()
            .map_err(|_| "Cannot locate the GrassClient executable".to_owned())?;
        let level = self.level_id();

        let application: Vec<u16> = exe
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut command: Vec<u16> = Vec::new();
        command.push(u16::from(b'"'));
        command.extend(exe.as_os_str().encode_wide());
        command.push(u16::from(b'"'));
        command.extend(format!(" {PPL_FLAG} {level}").encode_utf16());
        command.push(0);

        let mut size = 0usize;
        let _ = unsafe { InitializeProcThreadAttributeList(None, 1, None, &mut size) };
        if size == 0 {
            return Err("PPL attribute list initialization failed".to_owned());
        }
        // The opaque attribute list requires pointer alignment, so back it
        // with usize elements instead of a byte buffer.
        let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
        unsafe { InitializeProcThreadAttributeList(Some(list), 1, None, &mut size) }.map_err(
            |error| {
                format!(
                    "PPL attribute list init failed (Win32 {})",
                    win32_code(error)
                )
            },
        )?;

        struct AttributeGuard(LPPROC_THREAD_ATTRIBUTE_LIST);
        impl Drop for AttributeGuard {
            fn drop(&mut self) {
                unsafe { DeleteProcThreadAttributeList(self.0) };
            }
        }
        let list = AttributeGuard(list);

        unsafe {
            UpdateProcThreadAttribute(
                list.0,
                0,
                PROC_THREAD_ATTRIBUTE_PROTECTION_LEVEL as usize,
                Some((&raw const level).cast::<std::ffi::c_void>()),
                size_of::<u32>(),
                None,
                None,
            )
        }
        .map_err(|error| format!("PPL attribute rejected (Win32 {})", win32_code(error)))?;

        let mut startup = STARTUPINFOEXW::default();
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        startup.lpAttributeList = list.0;
        let mut process = PROCESS_INFORMATION::default();
        let created = unsafe {
            CreateProcessW(
                windows::core::PCWSTR(application.as_ptr()),
                Some(windows::core::PWSTR(command.as_mut_ptr())),
                None,
                None,
                false,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_PROTECTED_PROCESS,
                None,
                windows::core::PCWSTR::null(),
                &startup.StartupInfo,
                &mut process,
            )
        };
        created.map_err(|error| format!("PPL launch denied (Win32 {})", win32_code(error)))?;
        unsafe {
            let _ = CloseHandle(process.hThread);
            let _ = CloseHandle(process.hProcess);
        }
        RELAUNCH.store(true, Ordering::Release);
        Ok(())
    }
}

#[cfg(not(test))]
fn win32_code(error: windows::core::Error) -> u32 {
    error.code().0 as u32 & 0xFFFF
}

impl ModuleLifecycle for Protection {
    fn set_enabled(&mut self, enabled: bool) -> Option<ModuleEvent> {
        if self.is_enabled() == enabled {
            return None;
        }
        self.error = None;
        if !enabled {
            // Protection is a property of the process handed out at creation;
            // it stays effective until this instance exits.
            self.base.set_enabled(false);
            return Some(ModuleEvent::RedrawHud);
        }
        #[cfg(not(test))]
        match self.launch() {
            Ok(()) => self.base.set_enabled(true),
            Err(error) => {
                self.error = Some(error);
                self.base.set_enabled(false);
            }
        }
        #[cfg(test)]
        self.base.set_enabled(true);
        Some(ModuleEvent::RedrawHud)
    }
}
