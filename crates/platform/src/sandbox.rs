//! Lancement d'un worker sans droits (ADR-04).
//!
//! L'AppContainer retire tout accès aux fichiers de l'utilisateur et au réseau,
//! sauf les dossiers accordés un par un. Le Job Object limite la mémoire, interdit
//! de lancer un autre programme et arrête le worker si l'application disparaît.

use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use windows::Win32::Foundation::{
    HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, HLOCAL, LocalFree, SetHandleInformation,
    WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, SE_FILE_OBJECT, SetEntriesInAclW,
    SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_WELL_KNOWN_GROUP, TRUSTEE_W,
};
use windows::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows::Win32::Security::{
    DACL_SECURITY_INFORMATION, FreeSid, GetLengthSid, NO_INHERITANCE, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SUB_CONTAINERS_AND_OBJECTS_INHERIT,
};
use windows::Win32::Storage::FileSystem::{
    DELETE, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
};
use windows::Win32::System::JobObjects::{
    CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_JOB_MEMORY,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION,
    STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW, TerminateProcess,
    UpdateProcThreadAttribute, WaitForSingleObject,
};
use windows::core::{PCWSTR, PWSTR};

use crate::{failed, wide};

/// Identité sans droits, propre à l'application.
pub struct Sandbox {
    /// Copie du SID, alignée sur 32 bits comme Windows l'exige.
    sid: Vec<u32>,
    name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// Un fichier : le lire et l'exécuter.
    RunFile,
    /// Un dossier et tout ce qu'il contiendra : lire, écrire, supprimer.
    WriteFolder,
}

pub struct Worker {
    process: OwnedHandle,
    /// Fermer ce descripteur arrête le programme.
    _job: OwnedHandle,
    pub id: u32,
}

/// Bouts des tubes gardés par le cœur.
pub struct Pipes {
    pub to_worker: File,
    pub from_worker: File,
}

impl Sandbox {
    pub fn open(name: &str) -> io::Result<Self> {
        // Recréer une identité pendant qu'un programme démarre avec elle fait échouer ce
        // démarrage (« fichier introuvable ») : une seule création par application.
        static CREATED: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let mut known = CREATED.lock().unwrap_or_else(PoisonError::into_inner);
        let first = !known.iter().any(|n| n == name);
        let text = name;
        let wide_name = wide(name)?;
        let name = PCWSTR(wide_name.as_ptr());
        // SAFETY: texte terminé par zéro ; le SID rendu est copié puis libéré.
        unsafe {
            let sid = if first {
                CreateAppContainerProfile(name, name, name, None)
                    .or_else(|_| DeriveAppContainerSidFromAppContainerName(name))
            } else {
                DeriveAppContainerSidFromAppContainerName(name)
            }
            .map_err(failed)?;
            if first {
                known.push(text.to_owned());
            }
            let bytes = GetLengthSid(sid) as usize;
            let mut copy = vec![0u32; bytes.div_ceil(4)];
            std::ptr::copy_nonoverlapping(sid.0.cast::<u8>(), copy.as_mut_ptr().cast(), bytes);
            FreeSid(sid);
            Ok(Self {
                sid: copy,
                name: text.to_owned(),
            })
        }
    }

    /// Refait l'identité dans Windows quand aucun programme ne démarre plus avec elle : deux
    /// copies de l'application lancées au même instant peuvent la laisser à moitié écrite.
    /// Les droits déjà donnés restent bons, le SID ne dépend que du nom.
    pub fn repair(&self) -> io::Result<()> {
        let name = wide(&self.name)?;
        let name = PCWSTR(name.as_ptr());
        // SAFETY: texte terminé par zéro ; le SID rendu est libéré aussitôt.
        unsafe {
            let sid = CreateAppContainerProfile(name, name, name, None).or_else(|_| {
                let _ = DeleteAppContainerProfile(name);
                CreateAppContainerProfile(name, name, name, None)
            });
            FreeSid(sid.map_err(failed)?);
        }
        Ok(())
    }

    /// Retire l'identité de Windows, à la désinstallation.
    pub fn remove(name: &str) -> io::Result<()> {
        let name = wide(name)?;
        // SAFETY: texte terminé par zéro.
        unsafe { DeleteAppContainerProfile(PCWSTR(name.as_ptr())).map_err(failed) }
    }

    fn sid(&self) -> PSID {
        PSID(self.sid.as_ptr().cast_mut().cast())
    }

    /// Ajoute un droit. Refaire le même appel ne change rien.
    pub fn grant(&self, path: &Path, access: Access) -> io::Result<()> {
        let path = wide(path)?;
        let path = PCWSTR(path.as_ptr());
        let (rights, inheritance) = match access {
            Access::RunFile => (FILE_GENERIC_READ | FILE_GENERIC_EXECUTE, NO_INHERITANCE),
            Access::WriteFolder => (
                FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE,
                SUB_CONTAINERS_AND_OBJECTS_INHERIT,
            ),
        };
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: rights.0,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: inheritance,
            Trustee: TRUSTEE_W {
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
                ptstrName: PWSTR(self.sid().0.cast()),
                ..Default::default()
            },
        };
        let mut old = std::ptr::null_mut();
        let mut new = std::ptr::null_mut();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `old` vit dans `descriptor`, libéré après son dernier usage ; `new`
        // est alloué par Windows et libéré ici ; le SID vit autant que `self`.
        unsafe {
            GetNamedSecurityInfoW(
                path,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(&raw mut old),
                None,
                &raw mut descriptor,
            )
            .ok()
            .map_err(failed)?;
            let merged = SetEntriesInAclW(Some(&[entry]), Some(old), &raw mut new).ok();
            let done = merged.and_then(|()| {
                SetNamedSecurityInfoW(
                    path,
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    None,
                    None,
                    Some(new),
                    None,
                )
                .ok()
            });
            LocalFree(Some(HLOCAL(new.cast())));
            LocalFree(Some(HLOCAL(descriptor.0)));
            done.map_err(failed)
        }
    }

    /// Lance `program` dans `folder`, avec deux tubes pour seule liaison. `quiet` : il passe
    /// après les autres programmes quand le processeur est demandé.
    pub fn spawn(
        &self,
        program: &Path,
        arguments: &[&str],
        folder: &Path,
        max_memory: u64,
        quiet: bool,
    ) -> io::Result<(Worker, Pipes)> {
        let (their_input, to_worker) = pipe(true)?;
        let (from_worker, their_output) = pipe(false)?;
        let program_text = program.as_os_str().to_string_lossy();
        if program_text.contains('"') || arguments.iter().any(|a| a.contains(['"', ' '])) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut command = wide(format!("\"{program_text}\" {}", arguments.join(" ")))?;
        let (application, folder) = (wide(program)?, wide(folder)?);
        let job = job(max_memory)?;

        let priority = if quiet {
            BELOW_NORMAL_PRIORITY_CLASS
        } else {
            PROCESS_CREATION_FLAGS::default()
        };
        let handles = [
            HANDLE(their_input.as_raw_handle()),
            HANDLE(their_output.as_raw_handle()),
        ];
        let capabilities = SECURITY_CAPABILITIES {
            AppContainerSid: self.sid(),
            ..Default::default()
        };
        let jobs = [HANDLE(job.as_raw_handle())];
        let mut bytes = 0usize;
        // SAFETY: le premier appel ne fait que rendre la taille. `buffer`, `handles`,
        // `jobs` et `capabilities` vivent jusqu'après CreateProcessW. Les descripteurs rendus
        // sont neufs et confiés à un seul propriétaire.
        unsafe {
            let _ = InitializeProcThreadAttributeList(None, 3, None, &raw mut bytes);
            let mut buffer = vec![0u64; bytes.div_ceil(8)];
            let list = LPPROC_THREAD_ATTRIBUTE_LIST(buffer.as_mut_ptr().cast());
            InitializeProcThreadAttributeList(Some(list), 3, None, &raw mut bytes)
                .map_err(failed)?;
            // Seuls les deux tubes sont hérités, quoi que l'application ait d'ouvert.
            let handle_list = UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                Some(handles.as_ptr().cast::<c_void>()),
                size_of_val(&handles),
                None,
                None,
            );
            let isolation = UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                Some((&raw const capabilities).cast::<c_void>()),
                size_of_val(&capabilities),
                None,
                None,
            );
            // Le programme naît dans ses limites : si l'application est tuée à cet
            // instant précis, il part avec elle au lieu de rester en pause pour toujours.
            let limits = UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_JOB_LIST as usize,
                Some(jobs.as_ptr().cast::<c_void>()),
                size_of_val(&jobs),
                None,
                None,
            );
            let startup = STARTUPINFOEXW {
                StartupInfo: STARTUPINFOW {
                    cb: size_of::<STARTUPINFOEXW>() as u32,
                    dwFlags: STARTF_USESTDHANDLES,
                    hStdInput: handles[0],
                    hStdOutput: handles[1],
                    ..Default::default()
                },
                lpAttributeList: list,
            };
            let mut info = PROCESS_INFORMATION::default();
            let ready = handle_list.and(isolation).and(limits);
            let created = ready.and_then(|()| {
                CreateProcessW(
                    PCWSTR(application.as_ptr()),
                    Some(PWSTR(command.as_mut_ptr())),
                    None,
                    None,
                    true,
                    EXTENDED_STARTUPINFO_PRESENT | CREATE_NO_WINDOW | priority,
                    None,
                    PCWSTR(folder.as_ptr()),
                    &startup.StartupInfo,
                    &raw mut info,
                )
            });
            DeleteProcThreadAttributeList(list);
            created.map_err(failed)?;
            let process = OwnedHandle::from_raw_handle(info.hProcess.0);
            drop(OwnedHandle::from_raw_handle(info.hThread.0));
            let worker = Worker {
                process,
                _job: job,
                id: info.dwProcessId,
            };
            let pipes = Pipes {
                to_worker: File::from(to_worker),
                from_worker: File::from(from_worker),
            };
            Ok((worker, pipes))
        }
    }
}

impl Worker {
    pub fn kill(&self) {
        // SAFETY: descripteur possédé ; arrêter un programme déjà fini est sans effet.
        unsafe {
            let _ = TerminateProcess(HANDLE(self.process.as_raw_handle()), 1);
        }
    }

    /// `true` si le programme s'est arrêté dans ce délai.
    pub fn wait(&self, limit: Duration) -> bool {
        let limit = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: descripteur possédé.
        unsafe { WaitForSingleObject(HANDLE(self.process.as_raw_handle()), limit) == WAIT_OBJECT_0 }
    }
}

/// Rend (lecture, écriture). Seul le bout du worker peut être hérité.
fn pipe(worker_reads: bool) -> io::Result<(OwnedHandle, OwnedHandle)> {
    let inherited = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        bInheritHandle: true.into(),
        ..Default::default()
    };
    let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
    // SAFETY: descripteurs neufs, confiés aussitôt à un seul propriétaire.
    unsafe {
        CreatePipe(
            &raw mut read,
            &raw mut write,
            Some(&raw const inherited),
            1 << 20,
        )
        .map_err(failed)?;
        let pair = (
            OwnedHandle::from_raw_handle(read.0),
            OwnedHandle::from_raw_handle(write.0),
        );
        let ours = if worker_reads { write } else { read };
        SetHandleInformation(ours, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0)).map_err(failed)?;
        Ok(pair)
    }
}

fn job(max_memory: u64) -> io::Result<OwnedHandle> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
        | JOB_OBJECT_LIMIT_JOB_MEMORY;
    limits.BasicLimitInformation.ActiveProcessLimit = 1;
    limits.JobMemoryLimit = max_memory as usize;
    // SAFETY: descripteur neuf, un seul propriétaire ; la taille annoncée est la vraie.
    unsafe {
        let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, None).map_err(failed)?.0);
        SetInformationJobObject(
            HANDLE(job.as_raw_handle()),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast::<c_void>(),
            size_of_val(&limits) as u32,
        )
        .map_err(failed)?;
        Ok(job)
    }
}
