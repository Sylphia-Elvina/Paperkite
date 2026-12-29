pub mod catalog;
pub mod content;
pub mod font;
pub mod search;
pub mod snapshot;
pub mod sync;
pub mod system;
pub mod transfer;
pub mod trash;
pub mod workspace;

use std::path::Path;

use crate::error::PaperkiteResult;

pub use catalog::*;
pub use content::*;
pub use font::*;
pub use search::*;
pub use snapshot::*;
pub use sync::*;
pub use system::*;
pub use transfer::*;
pub use trash::*;
pub use workspace::*;

pub(crate) fn log_cmd_result<T>(res: PaperkiteResult<T>) -> PaperkiteResult<T> {
    if let Err(ref err) = res {
        crate::logging::log_backend_error(err.code(), &err.to_string());
    }
    res
}

pub(crate) fn open_directory(path: &Path) -> PaperkiteResult<()> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer").arg(path).spawn()?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(path).spawn()?;
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open").arg(path).spawn()?;
        return Ok(());
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = path;
        return Err(crate::error::PaperkiteError::InvalidInput(
            "移动端暂不支持直接打开系统目录".into(),
        ));
    }
    #[allow(unreachable_code)]
    Ok(())
}
